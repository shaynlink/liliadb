//! Reed-Solomon parity management, background self-healing, and flash fault tolerance.
//!
//! Provides the companion `.rsp` (Reed-Solomon Parity) sidecar manager for `LiliaDB` databases.
//! Organizes pages into groups, computes mathematical parity and 16-byte BLAKE3 checksums,
//! detects physical NAND flash bitflips, and performs in-flight page reconstruction.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use lilia_core::parity::{
    compute_page_checksum, PageRepairOutcome, ParityConfig, ReedSolomon, RepairSummary,
};
use lilia_core::{ErrorCode, LiliaError, Result};

/// Magic header bytes for the `.rsp` companion file: "LILIARSP".
pub const PARITY_MAGIC: &[u8; 8] = b"LILIARSP";

/// Current `.rsp` format version.
pub const PARITY_FORMAT_VERSION: u32 = 1;

/// Fixed 64-byte file header for `.rsp` sidecars.
pub const HEADER_SIZE: u64 = 64;

/// Manages the Reed-Solomon parity file and performs on-the-fly auto-repair.
#[derive(Debug)]
pub struct ParityManager {
    db_path: PathBuf,
    parity_path: PathBuf,
    config: ParityConfig,
    codec: ReedSolomon,
    lock: Mutex<()>,
}

impl ParityManager {
    /// Creates a new parity manager for the given database path and configuration.
    ///
    /// # Errors
    /// Returns an error if parity configuration is invalid.
    pub fn new(db_path: impl Into<PathBuf>, config: ParityConfig) -> Result<Self> {
        config.validate()?;
        let db_path = db_path.into();
        let parity_path = PathBuf::from(format!("{}.rsp", db_path.to_string_lossy()));
        let codec = ReedSolomon::new(config.data_shards, config.parity_shards)?;

        Ok(Self {
            db_path,
            parity_path,
            config,
            codec,
            lock: Mutex::new(()),
        })
    }

    #[must_use]
    pub fn parity_path(&self) -> &Path {
        &self.parity_path
    }

    #[must_use]
    pub const fn config(&self) -> &ParityConfig {
        &self.config
    }

    /// Fixed size in bytes of a single group record in the `.rsp` file.
    #[must_use]
    pub fn group_record_size(&self, page_size: usize) -> usize {
        // Group header: 8 bytes group_index + 4 bytes page_count + 4 bytes reserved = 16 bytes
        // Checksums: data_shards * 16 bytes
        // Parity blocks: parity_shards * page_size
        16 + (self.config.data_shards * 16) + (self.config.parity_shards * page_size)
    }

    /// Computes the database page size from the SQLite header or defaults to 4096.
    fn detect_page_size(&self) -> usize {
        let Ok(mut file) = File::open(&self.db_path) else {
            return 4096;
        };
        let mut header = [0u8; 100];
        if file.read_exact(&mut header).is_err() {
            return 4096;
        }

        if &header[..16] != b"SQLite format 3\0" {
            return 4096;
        }

        let raw_size = u16::from_be_bytes([header[16], header[17]]);
        if raw_size == 1 {
            65536
        } else if raw_size >= 512 && raw_size.is_power_of_two() {
            raw_size as usize
        } else {
            4096
        }
    }

    /// Synchronizes Reed-Solomon parity blocks for all pages currently in the database file.
    ///
    /// # Errors
    /// Returns an error if reading database pages or writing the `.rsp` file fails.
    pub fn sync_all(&self) -> Result<()> {
        let _guard = self.lock.lock().map_err(|_| {
            LiliaError::new(ErrorCode::Storage, "parity manager lock poisoned", false)
        })?;

        if !self.db_path.exists() {
            return Ok(());
        }

        let mut db_file = File::open(&self.db_path).map_err(io_error("cannot open db file"))?;
        let file_len = db_file
            .metadata()
            .map_err(io_error("cannot get db metadata"))?
            .len();

        let page_size = self.detect_page_size();
        if file_len < page_size as u64 {
            return Ok(());
        }

        let total_pages = usize::try_from(file_len / page_size as u64).map_err(|_| {
            LiliaError::new(
                ErrorCode::Storage,
                "database has too many pages for this platform",
                false,
            )
        })?;
        let k = self.config.data_shards;
        let m = self.config.parity_shards;
        let total_groups = total_pages.div_ceil(k);
        let record_size = self.group_record_size(page_size);

        let mut parity_file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.parity_path)
            .map_err(io_error("cannot open parity file"))?;

        let header = ParityHeader {
            page_size: header_u32(page_size, "page size")?,
            data_shards: header_u32(k, "data shard count")?,
            parity_shards: header_u32(m, "parity shard count")?,
            total_groups: total_groups as u64,
            total_pages: total_pages as u64,
        };
        parity_file
            .seek(SeekFrom::Start(0))
            .map_err(io_error("seek parity header error"))?;
        parity_file
            .write_all(&header.encode())
            .map_err(io_error("write parity header error"))?;

        // Iterate groups and calculate parity
        let mut page_buffers = vec![vec![0u8; page_size]; k];
        let mut parity_buffers = vec![vec![0u8; page_size]; m];

        for g in 0..total_groups {
            let start_page = g * k + 1;
            let end_page = ((g + 1) * k).min(total_pages);
            let active_count = end_page - start_page + 1;

            let mut checksums = vec![[0u8; 16]; k];
            for (slot_idx, p_id) in (start_page..=end_page).enumerate() {
                read_page(
                    &mut db_file,
                    p_id as u64,
                    &mut page_buffers[slot_idx],
                    "page",
                )?;
                checksums[slot_idx] = compute_page_checksum(&page_buffers[slot_idx]);
            }

            // Zero-fill remaining slots in last group if active_count < k
            for slot_idx in active_count..k {
                page_buffers[slot_idx].fill(0);
                checksums[slot_idx] = compute_page_checksum(&page_buffers[slot_idx]);
            }

            // Encode Reed-Solomon parity
            let data_slices: Vec<&[u8]> = page_buffers.iter().map(Vec::as_slice).collect();
            let mut parity_slices: Vec<&mut [u8]> =
                parity_buffers.iter_mut().map(Vec::as_mut_slice).collect();
            self.codec.encode(&data_slices, &mut parity_slices)?;

            // Group record: 16-byte header (index, page count, reserved), the k
            // checksums, then the m parity blocks.
            let mut record = Vec::with_capacity(record_size);
            record.extend_from_slice(&(g as u64).to_le_bytes());
            record.extend_from_slice(&header_u32(active_count, "group page count")?.to_le_bytes());
            record.extend_from_slice(&0u32.to_le_bytes());
            for checksum in &checksums {
                record.extend_from_slice(checksum);
            }
            for parity_block in &parity_buffers {
                record.extend_from_slice(parity_block);
            }

            let group_offset = HEADER_SIZE + (g as u64 * record_size as u64);
            parity_file
                .seek(SeekFrom::Start(group_offset))
                .map_err(io_error(format!("seek group {g} error")))?;
            parity_file
                .write_all(&record)
                .map_err(io_error(format!("write group {g} record error")))?;
        }

        parity_file
            .sync_all()
            .map_err(io_error("sync parity file error"))
    }

    /// Verifies whether page `page_id` (1-indexed) in the database matches its stored parity checksum.
    ///
    /// # Errors
    /// Returns error on I/O failure or if parity file has not been initialized.
    pub fn verify_page(&self, page_id: u32) -> Result<bool> {
        if page_id == 0 || !self.parity_path.exists() || !self.db_path.exists() {
            return Ok(true);
        }

        let _guard = self.lock.lock().map_err(|_| {
            LiliaError::new(ErrorCode::Storage, "parity manager lock poisoned", false)
        })?;

        let page_size = self.detect_page_size();
        let k = self.config.data_shards;
        let g = (page_id as usize - 1) / k;
        let slot_in_group = (page_id as usize - 1) % k;
        let record_size = self.group_record_size(page_size);

        let mut parity_file =
            File::open(&self.parity_path).map_err(io_error("cannot open parity file"))?;
        let Some(header) = ParityHeader::read(&mut parity_file) else {
            return Ok(true);
        };
        if u64::from(page_id) > header.total_pages {
            return Ok(true);
        }

        let checksum_offset =
            HEADER_SIZE + (g as u64 * record_size as u64) + 16 + (slot_in_group as u64 * 16);
        parity_file
            .seek(SeekFrom::Start(checksum_offset))
            .map_err(io_error("seek checksum offset error"))?;
        let mut expected_checksum = [0u8; 16];
        parity_file
            .read_exact(&mut expected_checksum)
            .map_err(io_error("read checksum error"))?;

        let mut db_file = File::open(&self.db_path).map_err(io_error("cannot open db file"))?;
        let file_len = db_file
            .metadata()
            .map_err(io_error("cannot get db metadata"))?
            .len();
        let page_offset = (u64::from(page_id) - 1) * page_size as u64;
        if page_offset + page_size as u64 > file_len {
            // Page is truncated or missing on disk
            return Ok(false);
        }

        let mut page_buf = vec![0u8; page_size];
        read_page(&mut db_file, u64::from(page_id), &mut page_buf, "db page")?;
        Ok(compute_page_checksum(&page_buf) == expected_checksum)
    }

    /// Reconstructs a corrupted database page in-place using Reed-Solomon erasure decoding.
    ///
    /// # Errors
    /// Returns error if the parity file is missing, surviving shards are insufficient,
    /// or physical rewrite fails.
    pub fn reconstruct_and_repair_page(&self, page_id: u32) -> Result<PageRepairOutcome> {
        if page_id == 0 {
            return Err(LiliaError::new(
                ErrorCode::InvalidInput,
                "page_id must be non-zero (1-indexed)",
                false,
            ));
        }

        let _guard = self.lock.lock().map_err(|_| {
            LiliaError::new(ErrorCode::Storage, "parity manager lock poisoned", false)
        })?;

        let page_size = self.detect_page_size();
        let k = self.config.data_shards;
        let g = (page_id as usize - 1) / k;
        let target_slot = (page_id as usize - 1) % k;

        let group = self.read_group_record(g, page_size)?;

        let mut db_file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.db_path)
            .map_err(io_error("cannot open db for repair write"))?;

        // Read and validate every other page of the group; slots past the
        // group's page count stay zero, as when the parity was computed.
        let start_page = g * k + 1;
        let mut data_buffers = vec![vec![0u8; page_size]; k];
        for (slot_idx, p_id) in (start_page..start_page + group.active_count).enumerate() {
            if slot_idx == target_slot {
                continue;
            }
            read_page(
                &mut db_file,
                p_id as u64,
                &mut data_buffers[slot_idx],
                "sister page",
            )?;
            if compute_page_checksum(&data_buffers[slot_idx]) != group.checksums[slot_idx] {
                return Err(LiliaError::new(
                    ErrorCode::Corrupt,
                    format!(
                        "multiple page corruptions in group {g}: sister page {p_id} also corrupted"
                    ),
                    false,
                ));
            }
        }

        // Reconstruct the erased page from the surviving data and parity shards.
        let shards: Vec<Option<&[u8]>> = data_buffers
            .iter()
            .enumerate()
            .map(|(slot_idx, buf)| (slot_idx != target_slot).then_some(buf.as_slice()))
            .chain(group.parity_blocks.iter().map(|p| Some(p.as_slice())))
            .collect();
        let recovered = self.codec.reconstruct_erased(&shards, &[target_slot])?;
        let Some((_, reconstructed_bytes)) = recovered.first() else {
            return Err(LiliaError::new(
                ErrorCode::Storage,
                format!("failed to reconstruct page {page_id}"),
                false,
            ));
        };
        if compute_page_checksum(reconstructed_bytes) != group.checksums[target_slot] {
            return Err(LiliaError::new(
                ErrorCode::Corrupt,
                format!("checksum of reconstructed page {page_id} does not match expected parity checksum"),
                false,
            ));
        }

        // Write the reconstructed page back to the database file
        let page_offset = (u64::from(page_id) - 1) * page_size as u64;
        db_file
            .seek(SeekFrom::Start(page_offset))
            .map_err(io_error("seek for repair write error"))?;
        db_file
            .write_all(reconstructed_bytes)
            .map_err(io_error("write repaired page error"))?;
        db_file
            .sync_all()
            .map_err(io_error("sync repaired page error"))?;

        Ok(PageRepairOutcome {
            page_id,
            group_index: g as u64,
            checksum_matches: true,
            bytes_reconstructed: page_size,
        })
    }

    /// Reads the record of group `g`: its page count, checksums and parity blocks.
    fn read_group_record(&self, g: usize, page_size: usize) -> Result<GroupRecord> {
        let mut parity_file = File::open(&self.parity_path)
            .map_err(io_error("cannot open parity file for repair"))?;
        let group_offset = HEADER_SIZE + (g as u64 * self.group_record_size(page_size) as u64);
        parity_file
            .seek(SeekFrom::Start(group_offset))
            .map_err(io_error("seek group record error"))?;

        let mut record_header = [0u8; 16];
        parity_file
            .read_exact(&mut record_header)
            .map_err(io_error("read group header error"))?;
        let [_, _, _, _, _, _, _, _, c0, c1, c2, c3, ..] = record_header;
        let active_count = usize::try_from(u32::from_le_bytes([c0, c1, c2, c3]))
            .unwrap_or(usize::MAX)
            .min(self.config.data_shards);

        let mut checksums = vec![[0u8; 16]; self.config.data_shards];
        for c in &mut checksums {
            parity_file
                .read_exact(c)
                .map_err(io_error("read group checksums error"))?;
        }
        let mut parity_blocks = vec![vec![0u8; page_size]; self.config.parity_shards];
        for p in &mut parity_blocks {
            parity_file
                .read_exact(p)
                .map_err(io_error("read parity block error"))?;
        }
        Ok(GroupRecord {
            active_count,
            checksums,
            parity_blocks,
        })
    }

    /// Patrolls all database pages and automatically repairs any detected bitflips or corruptions.
    ///
    /// # Errors
    /// Returns an error if parity file is unreadable.
    pub fn auto_repair_database(&self) -> Result<RepairSummary> {
        if !self.parity_path.exists() || !self.db_path.exists() {
            return Ok(RepairSummary::default());
        }

        let mut parity_file =
            File::open(&self.parity_path).map_err(io_error("cannot open parity file"))?;
        let Some(header) = ParityHeader::read(&mut parity_file) else {
            return Ok(RepairSummary::default());
        };

        let mut summary = RepairSummary {
            total_pages_inspected: usize::try_from(header.total_pages).unwrap_or(usize::MAX),
            total_groups_inspected: usize::try_from(header.total_groups).unwrap_or(usize::MAX),
            bitflips_detected: 0,
            pages_repaired: 0,
            unrecoverable_pages: 0,
        };

        // Page numbers are 32-bit in SQLite, so the scan stops at u32::MAX.
        let last_page = u32::try_from(header.total_pages).unwrap_or(u32::MAX);
        for p_id in 1..=last_page {
            match self.verify_page(p_id) {
                Ok(true) => {}
                Ok(false) => {
                    summary.bitflips_detected += 1;
                    match self.reconstruct_and_repair_page(p_id) {
                        Ok(outcome) if outcome.checksum_matches => {
                            summary.pages_repaired += 1;
                        }
                        _ => {
                            summary.unrecoverable_pages += 1;
                        }
                    }
                }
                Err(_) => {
                    summary.unrecoverable_pages += 1;
                }
            }
        }

        Ok(summary)
    }
}

/// The fixed 64-byte header of a `.rsp` file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ParityHeader {
    page_size: u32,
    data_shards: u32,
    parity_shards: u32,
    total_groups: u64,
    total_pages: u64,
}

impl ParityHeader {
    fn encode(&self) -> [u8; 64] {
        let mut header = [0u8; 64];
        header[..8].copy_from_slice(PARITY_MAGIC);
        header[8..12].copy_from_slice(&PARITY_FORMAT_VERSION.to_le_bytes());
        header[12..16].copy_from_slice(&self.page_size.to_le_bytes());
        header[16..20].copy_from_slice(&self.data_shards.to_le_bytes());
        header[20..24].copy_from_slice(&self.parity_shards.to_le_bytes());
        header[24..32].copy_from_slice(&self.total_groups.to_le_bytes());
        header[32..40].copy_from_slice(&self.total_pages.to_le_bytes());
        header
    }

    /// Reads the header at the start of `file`; `None` if it is missing or not a `.rsp` header.
    fn read(file: &mut File) -> Option<Self> {
        let mut header = [0u8; 64];
        file.read_exact(&mut header).ok()?;
        if &header[..8] != PARITY_MAGIC {
            return None;
        }
        let u32_at = |at: usize| header[at..at + 4].try_into().ok().map(u32::from_le_bytes);
        let u64_at = |at: usize| header[at..at + 8].try_into().ok().map(u64::from_le_bytes);
        Some(Self {
            page_size: u32_at(12)?,
            data_shards: u32_at(16)?,
            parity_shards: u32_at(20)?,
            total_groups: u64_at(24)?,
            total_pages: u64_at(32)?,
        })
    }
}

/// One group record of a `.rsp` file.
struct GroupRecord {
    /// Database pages covered by the group; the last group may be partial.
    active_count: usize,
    checksums: Vec<[u8; 16]>,
    parity_blocks: Vec<Vec<u8>>,
}

/// Maps an I/O error to `ErrorCode::Io`, prefixed with `context`.
fn io_error(context: impl Into<String>) -> impl FnOnce(std::io::Error) -> LiliaError {
    let context = context.into();
    move |e| LiliaError::new(ErrorCode::Io, format!("{context}: {e}"), false)
}

/// Converts a header field to its on-disk `u32`.
fn header_u32(value: usize, field: &str) -> Result<u32> {
    u32::try_from(value).map_err(|_| {
        LiliaError::new(
            ErrorCode::Storage,
            format!("parity {field} {value} does not fit the .rsp header"),
            false,
        )
    })
}

/// Reads database page `page_id` (1-indexed) into `buf`, whose length is the page size.
fn read_page(db_file: &mut File, page_id: u64, buf: &mut [u8], what: &str) -> Result<()> {
    let offset = (page_id - 1) * buf.len() as u64;
    db_file
        .seek(SeekFrom::Start(offset))
        .map_err(io_error(format!("seek {what} {page_id} error")))?;
    db_file
        .read_exact(buf)
        .map_err(io_error(format!("read {what} {page_id} error")))
}

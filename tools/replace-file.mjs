import { copyFileSync, renameSync, rmSync } from "node:fs";

/**
 * Copy `source` over `destination` through a temporary file and an atomic rename.
 *
 * The destination gets a fresh inode instead of being rewritten in place: a native
 * addon that a running process already loaded keeps its old image, readers never see
 * a partial file, and macOS does not SIGKILL the next process that loads the addon
 * because a cached code signature no longer matches the file content.
 */
export function replaceFile(source, destination) {
  const temporary = `${destination}.${process.pid}.tmp`;
  try {
    copyFileSync(source, temporary);
    renameSync(temporary, destination);
  } finally {
    rmSync(temporary, { force: true });
  }
}

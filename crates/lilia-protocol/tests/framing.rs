use lilia_protocol::{read_frame, write_frame, Operation, Request};

#[tokio::test]
async fn frame_round_trip() {
    let (mut client, mut server) = tokio::io::duplex(4_096);
    let request = Request {
        id: "018f0000-0000-7000-8000-000000000001".into(),
        token: "secret".into(),
        deadline_ms: Some(1_000),
        operation: Operation::Handshake { major: 1, minor: 0 },
    };
    let expected_id = request.id.clone();
    let writer = tokio::spawn(async move { write_frame(&mut client, &request).await });
    let decoded: Request = read_frame(&mut server).await.expect("decode request");
    writer.await.expect("writer task").expect("write request");
    assert_eq!(decoded.id, expected_id);
    assert!(matches!(
        decoded.operation,
        Operation::Handshake { major: 1, minor: 0 }
    ));
}

#[test]
fn sync_frame_round_trip_from_unaligned_buffer() {
    use lilia_protocol::{decode_frame_payload, encode_frame, FRAME_HEADER_BYTES};

    let request = Request {
        id: "018f0000-0000-7000-8000-000000000002".into(),
        token: "secret".into(),
        deadline_ms: Some(5_000),
        operation: Operation::Handshake { major: 1, minor: 2 },
    };
    let frame = encode_frame(&request).expect("encode frame");
    let length = u32::from_be_bytes(frame[..FRAME_HEADER_BYTES].try_into().expect("header"));
    assert_eq!(length as usize, frame.len() - FRAME_HEADER_BYTES);

    // Shift the payload by one byte so it can never be 16-byte aligned, as with
    // a slice of a socket buffer owned by a foreign runtime.
    let mut shifted = vec![0_u8];
    shifted.extend_from_slice(&frame[FRAME_HEADER_BYTES..]);
    let decoded: Request = decode_frame_payload(&shifted[1..]).expect("decode payload");
    assert_eq!(decoded.id, request.id);
    assert_eq!(decoded.deadline_ms, Some(5_000));
    assert!(matches!(
        decoded.operation,
        Operation::Handshake { major: 1, minor: 2 }
    ));
}

#[test]
fn sync_decode_rejects_empty_and_malformed_payloads() {
    use lilia_protocol::decode_frame_payload;

    let empty = decode_frame_payload::<Request>(&[]).expect_err("empty payload rejected");
    assert_eq!(empty.kind(), std::io::ErrorKind::InvalidData);
    let garbage = decode_frame_payload::<Request>(&[0xff; 64]).expect_err("garbage rejected");
    assert_eq!(garbage.kind(), std::io::ErrorKind::InvalidData);
}

#[tokio::test]
async fn rejects_empty_frame() {
    use tokio::io::AsyncWriteExt;

    let (mut client, mut server) = tokio::io::duplex(4);
    client.write_u32(0).await.expect("write empty length");
    let error = read_frame::<Request>(&mut server)
        .await
        .expect_err("empty frame rejected");
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
}

#[tokio::test]
async fn subscribe_and_event_frame_round_trip() {
    use lilia_core::DatabaseEvent;
    use lilia_protocol::{Response, ResponseValue};

    let (mut client, mut server) = tokio::io::duplex(4_096);
    let request = Request {
        id: "sub-123".into(),
        token: "tok".into(),
        deadline_ms: None,
        operation: Operation::Subscribe {
            namespace: Some("users".into()),
        },
    };
    write_frame(&mut client, &request)
        .await
        .expect("write request");
    let decoded_req: Request = read_frame(&mut server).await.expect("read request");
    assert_eq!(decoded_req.id, "sub-123");
    assert!(matches!(
        decoded_req.operation,
        Operation::Subscribe { namespace: Some(ref ns) } if ns == "users"
    ));

    let response = Response {
        id: "sub-123".into(),
        result: Ok(ResponseValue::Event(DatabaseEvent::KvMutated {
            namespace: "users".into(),
            key: b"alice".to_vec(),
            version: Some(42),
            deleted: false,
        })),
    };
    write_frame(&mut server, &response)
        .await
        .expect("write response");
    let decoded_resp: Response = read_frame(&mut client).await.expect("read response");
    assert_eq!(decoded_resp.id, "sub-123");
    match decoded_resp.result.unwrap() {
        ResponseValue::Event(DatabaseEvent::KvMutated {
            namespace,
            key,
            version,
            deleted,
        }) => {
            assert_eq!(namespace, "users");
            assert_eq!(key, b"alice");
            assert_eq!(version, Some(42));
            assert!(!deleted);
        }
        other => panic!("unexpected response value: {other:?}"),
    }
}

#[derive(Debug, PartialEq, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(crate = rkyv, derive(Debug, PartialEq))]
struct FastIpcMessage {
    pub session_id: u64,
    pub command: String,
    pub payload: Vec<u8>,
}

#[tokio::test]
async fn rkyv_zero_copy_frame_round_trip() {
    use lilia_protocol::{read_archived_frame, write_archived_frame};
    use rkyv::util::AlignedVec;

    let (mut client, mut server) = tokio::io::duplex(4_096);
    let msg = FastIpcMessage {
        session_id: 10007,
        command: "QUERY_AGGREGATE".to_string(),
        payload: vec![1, 2, 3, 4, 5],
    };

    let writer = tokio::spawn(async move {
        write_archived_frame(&mut client, &msg)
            .await
            .expect("write archived frame");
    });

    let mut buf = AlignedVec::new();
    let archived = read_archived_frame::<FastIpcMessage>(&mut server, &mut buf)
        .await
        .expect("read archived frame");

    writer.await.expect("writer task");

    // Zero-copy in-situ assertions without deserialization!
    assert_eq!(archived.session_id.to_native(), 10007);
    assert_eq!(archived.command.as_str(), "QUERY_AGGREGATE");
    assert_eq!(archived.payload.as_slice(), &[1, 2, 3, 4, 5]);
}

use std::io::{Cursor, Read};
use termplex_host::protocol::{read_frame, write_frame, ErrorKind, Frame, Header, Message};

const WRITE_HEADER: &[u8] = br#"{"id":5,"terminal":"12345678-9abc-def0-1234-56789abcdef0","epoch":8,"message":{"type":"write","guard":"noPrompt","expectSeq":null}}"#;

struct OneByte<R>(R);

impl<R: Read> Read for OneByte<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = buf.len().min(1);
        self.0.read(&mut buf[..len])
    }
}

fn prefix(header_len: u32, body_len: u32) -> Vec<u8> {
    [header_len.to_le_bytes(), body_len.to_le_bytes()].concat()
}

fn wire(header: &[u8], body: &[u8]) -> Vec<u8> {
    [
        prefix(header.len() as u32, body.len() as u32).as_slice(),
        header,
        body,
    ]
    .concat()
}

#[test]
fn m34_frames_fragmented_and_bounded() {
    let body = b"\0\xff\n";
    let mut reader = OneByte(Cursor::new(wire(WRITE_HEADER, body)));
    let frame = read_frame(&mut reader).unwrap().unwrap();
    assert_eq!(frame.body, body);
    assert_eq!(frame.header.id, 5);
    assert!(read_frame(&mut reader).unwrap().is_none());
    let mut encoded = Vec::new();
    write_frame(&mut encoded, &frame).unwrap();
    assert_eq!(encoded, wire(WRITE_HEADER, body));

    for (header_len, body_len) in [(0, 0), (65_537, 0), (1, 65_537), (u32::MAX, u32::MAX)] {
        let mut reader = Cursor::new(prefix(header_len, body_len));
        assert_eq!(
            read_frame(&mut reader).unwrap_err().code,
            ErrorKind::BadFrame
        );
        assert_eq!(reader.position(), 8);
    }
    let encoded = wire(WRITE_HEADER, body);
    for end in [1, 7, 8, 9, encoded.len() - 1] {
        assert_eq!(
            read_frame(&mut &encoded[..end]).unwrap_err().code,
            ErrorKind::BadFrame
        );
    }
    let mut max_header = WRITE_HEADER.to_vec();
    max_header.resize(65_536, b' ');
    let max_body = vec![0xff; 65_536];
    assert_eq!(
        read_frame(&mut wire(&max_header, &max_body).as_slice())
            .unwrap()
            .unwrap()
            .body,
        max_body
    );

    for header in [
        b"\xff".as_slice(),
        br#"{"id":1,"terminal":null,"epoch":null,"message":{"type":"unknown"}}"#,
        br#"{"id":1,"terminal":"invalid","epoch":1,"message":{"type":"forget"}}"#,
    ] {
        assert_eq!(
            read_frame(&mut wire(header, &[]).as_slice())
                .unwrap_err()
                .code,
            ErrorKind::BadFrame
        );
    }
    let list = br#"{"id":1,"terminal":null,"epoch":null,"message":{"type":"list"}}"#;
    assert_eq!(
        read_frame(&mut wire(list, body).as_slice())
            .unwrap_err()
            .code,
        ErrorKind::BadFrame
    );
    let bad_frame = Frame {
        header: Header {
            id: 1,
            terminal: None,
            epoch: None,
            message: Message::List,
        },
        body: body.to_vec(),
    };
    let mut output = Vec::new();
    assert_eq!(
        write_frame(&mut output, &bad_frame).unwrap_err().code,
        ErrorKind::BadFrame
    );
    assert!(output.is_empty());
}

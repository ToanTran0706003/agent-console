#![cfg(windows)]

mod support;

use std::io::Write;
use support::{read_reply, send, HostProcess};
use termplex_host::protocol::Message;

#[test]
fn m34_real_binary_private_pipe() {
    let mut host = HostProcess::start();
    let mut client = host.connect();
    host.hello(&mut client, None, 0);
    send(&mut client, 2, Message::List);
    let listed = read_reply(&client).unwrap().expect("list reply");
    assert_eq!(listed.header.id, 2);
    assert!(matches!(listed.header.message, Message::Listed { terminals } if terminals.is_empty()));

    let mut wrong = host.connect();
    send(
        &mut wrong,
        1,
        Message::Hello {
            token: "f".repeat(64),
            protocol: 1,
            claim: None,
        },
    );
    assert!(read_reply(&wrong).unwrap().is_none());

    let mut malformed = host.connect();
    malformed.write_all(&[1, 0, 1, 0, 0, 0, 0, 0]).unwrap();
    assert!(read_reply(&malformed).unwrap().is_none());

    drop(client);
    host.hello(&mut host.connect(), None, 0);
    host.stop();
}

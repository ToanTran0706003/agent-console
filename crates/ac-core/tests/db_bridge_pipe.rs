#![cfg(windows)]
//! The whole bridge over a real Windows named pipe: an MCP client on stdio, the bridge, the app's pipe server.

use std::sync::{Arc, Mutex};

use ac_core::pgclient::bridge::{serve_stdio, BridgeServer, ToolCall, ToolHandler};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

async fn send(w: &mut (impl AsyncWriteExt + Unpin), v: Value) {
    w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
}

async fn reply(r: &mut (impl AsyncBufReadExt + Unpin)) -> Value {
    let mut line = String::new();
    r.read_line(&mut line).await.unwrap();
    serde_json::from_str(&line).unwrap()
}

// S-DB-4
#[tokio::test]
async fn a_tool_call_crosses_the_real_named_pipe_and_unregister_ends_the_bridge() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let handler: ToolHandler = Arc::new(move |call: ToolCall| {
        log.lock()
            .unwrap()
            .push((call.session_id, call.tool, call.tool_use_id));
        Box::pin(async move { Ok(json!({"rows": [["42"]], "sql": call.arguments["sql"]})) })
    });
    let server = BridgeServer::new(handler);
    let launch = server.register("session-1").unwrap();

    let (client, bridge) = tokio::io::duplex(8192);
    let (read, mut write) = tokio::io::split(client);
    let (input, output) = tokio::io::split(bridge);
    let mut read = BufReader::new(read);
    let (pipe, token) = (launch.pipe.clone(), launch.token.clone());
    let task =
        tokio::spawn(
            async move { serve_stdio(BufReader::new(input), output, &pipe, &token).await },
        );

    send(&mut write, json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})).await;
    assert_eq!(
        reply(&mut read).await["result"]["protocolVersion"],
        "2025-11-25"
    );
    send(&mut write, json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{
        "name":"db_query","arguments":{"sql":"select 42"},"_meta":{"claudecode/toolUseId":"toolu_1"}}})).await;
    let answer = reply(&mut read).await;
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    let text: Value =
        serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(text, json!({"rows": [["42"]], "sql": "select 42"}));
    assert_eq!(
        *seen.lock().unwrap(),
        [(
            "session-1".into(),
            "db_query".into(),
            Some("toolu_1".into())
        )]
    );

    // One client per session: with the right name (and the token in hand) nobody else gets in while the bridge is
    // connected, nor after it is gone; only a new launch (a new register) opens a new pipe.
    let open = || tokio::net::windows::named_pipe::ClientOptions::new().open(&launch.pipe);
    assert!(
        open().is_err(),
        "a second client must not connect while the bridge holds the pipe"
    );
    server.unregister("session-1");
    let ended = tokio::time::timeout(std::time::Duration::from_secs(5), task).await;
    assert!(ended.is_ok(), "the bridge must end when its pipe closes");
    assert!(open().is_err(), "the pipe name must die with the session");
    let relaunch = server.register("session-1").unwrap();
    assert_ne!(relaunch.pipe, launch.pipe);
    assert_ne!(relaunch.token, launch.token);
    server.unregister("session-1");
}

// S-DB-4
#[tokio::test]
async fn the_pipe_refuses_a_second_client_after_the_bridge_exited_on_its_own() {
    let handler: ToolHandler = Arc::new(|_call: ToolCall| Box::pin(async { Ok(json!({})) }));
    let server = BridgeServer::new(handler);
    let launch = server.register("session-2").unwrap();
    let (client, bridge) = tokio::io::duplex(8192);
    let (input, output) = tokio::io::split(bridge);
    let (pipe, token) = (launch.pipe.clone(), launch.token.clone());
    let task =
        tokio::spawn(
            async move { serve_stdio(BufReader::new(input), output, &pipe, &token).await },
        );
    let (read, mut write) = tokio::io::split(client);
    let mut read = BufReader::new(read);
    send(&mut write, json!({"jsonrpc":"2.0","id":0,"method":"ping"})).await;
    assert_eq!(reply(&mut read).await["id"], 0);
    // The agent ends: stdin closes, the bridge exits and drops its end of the pipe.
    write.shutdown().await.unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), task)
        .await
        .expect("the bridge must end when stdin closes")
        .unwrap()
        .ok();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let reconnect = tokio::net::windows::named_pipe::ClientOptions::new().open(&launch.pipe);
    assert!(
        reconnect.is_err(),
        "after the bridge exited, the same name and token must not open the pipe again"
    );
    server.unregister("session-2");
}

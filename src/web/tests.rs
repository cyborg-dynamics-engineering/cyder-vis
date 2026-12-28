use super::*;
use crate::popup::testing::button_pos;
use serde_json::{Value, json};

#[tokio::test(start_paused = true)]
async fn only_local_requests_with_the_launch_key_can_reach_the_gui() {
    let (requests, rx) = mpsc::sync_channel(1);
    let server = Server {
        host: "127.0.0.1:8080".into(),
        key: "private".into(),
        requests,
    };
    let mut headers = HeaderMap::new();
    headers.insert(header::HOST, "127.0.0.1:8080".parse().unwrap());
    headers.insert(header::ORIGIN, "http://127.0.0.1:8080".parse().unwrap());
    headers.insert("x-cydervis", "private".parse().unwrap());
    for (name, wrong) in [
        ("host", "example.org"),
        ("origin", "http://127.0.0.1:8081"),
        ("x-cydervis", "expired"),
    ] {
        let mut invalid = headers.clone();
        invalid.remove(name);
        for _ in 0..2 {
            let status = frame(State(server.clone()), invalid.clone(), Bytes::new())
                .await
                .unwrap_err();
            assert_eq!(status, StatusCode::FORBIDDEN);
            assert_eq!(
                watch_tx(State(server.clone()), invalid.clone()).await,
                Err(StatusCode::FORBIDDEN)
            );
            invalid.insert(name, wrong.parse().unwrap());
        }
    }
    let watcher = tokio::spawn(watch_tx(State(server.clone()), headers.clone()));
    tokio::task::yield_now().await;
    assert!(rx.try_recv().is_err());
    // Keep the session alive across a browser timer freeze longer than
    // both the 2 s transmit deadline and the 30 s disconnect timeout.
    for _ in 0..65 {
        tokio::time::advance(Duration::from_millis(500)).await;
        tokio::task::yield_now().await;
        let Request::KeepAlive(ack) = rx.try_recv().unwrap() else {
            panic!("Unexpected request during background transmission");
        };
        ack.send(()).unwrap();
        tokio::task::yield_now().await;
    }
    watcher.abort();
    assert!(watcher.await.unwrap_err().is_cancelled());
    assert!(matches!(rx.try_recv(), Ok(Request::StopTx)));
    assert_eq!(
        frame(State(server), headers, Bytes::new())
            .await
            .unwrap_err(),
        StatusCode::BAD_REQUEST
    );
}

#[test]
fn browser_clicks_use_the_desktop_tabs_and_reload_restores_the_atlas() {
    let ctx = egui::Context::default();
    ctx.set_embed_viewports(true);
    let mut app = App::browser(&ctx, false).unwrap();
    let mut painter = paint::Painter::default();
    let mut time = 0.;
    let mut draw = |events: Value, fresh: bool| {
        let input: input::Frame = serde_json::from_value(json!({
            "fresh":fresh, "visible":true, "size":[1280,800], "scale":1, "focused":true,
            "modifiers":0, "events":events
        }))
        .unwrap();
        time += 0.02;
        let output = ctx.run(input.into_raw(time), |ctx| app.draw(ctx));
        let packet = painter.encode(&ctx, output.clone(), fresh);
        let offset = u32::from_le_bytes(packet[..4].try_into().unwrap()) as usize;
        assert_eq!(offset % 4, 0);
        let header: Value = serde_json::from_slice(&packet[4..offset]).unwrap();
        let textures = header["textures"].as_array().unwrap();
        let meshes = header["meshes"].as_array().unwrap();
        if fresh {
            assert!(textures.iter().any(|t| t["id"] == 0 && t["pos"].is_null()));
        }
        assert!(!meshes.is_empty());
        let mut bytes = offset as u64;
        for texture in textures {
            let size = &texture["size"];
            bytes += size[0].as_u64().unwrap() * size[1].as_u64().unwrap() * 4;
        }
        for mesh in meshes {
            bytes +=
                mesh["vertices"].as_u64().unwrap() * 20 + mesh["indices"].as_u64().unwrap() * 4;
        }
        assert_eq!(bytes, packet.len() as u64);
        output
    };
    draw(json!([]), true);
    let output = draw(json!([]), false);
    for tab in [
        "Interface",
        "Dashboard",
        "Receive",
        "Timing",
        "Transmit",
        "DBC",
        "Trace",
        "Web · RX only",
    ] {
        button_pos(&output, tab);
    }
    let egui::Pos2 { x, y } = button_pos(&output, "Receive");
    draw(json!([{"move":[x,y]},{"button":[x,y,0,true,0]}]), false);
    draw(json!([{"button":[x,y,0,false,0]}]), false);
    button_pos(&draw(json!([]), true), "Pause view");
}

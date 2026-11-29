//! The page's script, tested without a browser (#111): the editor's logic lives in
//! `static/editor.js`, apart from the page's drawing, and `tests/page/*.test.js` drive it
//! with Node's own test runner. Node runs on GitHub's runners; where it isn't installed the
//! test says so and passes, so `cargo test` still runs on a machine without it.
//!
//! Also: the page loads `editor.js`, which the server serves beside it.

use std::path::Path;
use std::process::Command;

use mudparty_server::Server;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[test]
fn the_page_script_tests_pass_under_node() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page");
    let version = Command::new("node").arg("--version").output();
    let Some(v) = version.ok().filter(|o| o.status.success()) else {
        eprintln!("node isn't installed: the page script's tests are skipped");
        return;
    };
    eprintln!("node {}", String::from_utf8_lossy(&v.stdout).trim());
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.to_string_lossy().ends_with(".test.js"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no tests in {}", dir.display());
    let out = Command::new("node")
        .arg("--test")
        .args(&files)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.status.success(),
        "the page script's tests failed:\n{text}"
    );
}

async fn get(addr: std::net::SocketAddr, path: &str) -> String {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).await.unwrap();
    out
}

#[tokio::test(flavor = "multi_thread")]
async fn the_page_loads_the_editor_script_the_server_serves() {
    let dir = tempfile::tempdir().unwrap();
    let db = mp_silvermere::stock_template()
        .display()
        .to_string()
        .replace('\\', "/");
    std::fs::write(
        dir.path().join("mudparty.toml"),
        format!(
            "schema = 1\n[game]\nhost = \"127.0.0.1\"\nport = 2323\n[gamedata]\nsilvermere_db = \"{db}\"\n"
        ),
    )
    .unwrap();
    let server = Server::start(dir.path()).await.unwrap();
    let addr = mudparty_server::web::serve(server.clone(), "127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let page = get(addr, "/").await;
    assert!(
        page.contains("<script src=\"editor.js\"></script>"),
        "{page}"
    );
    let js = get(addr, "/editor.js").await;
    assert!(js.starts_with("HTTP/1.1 200"), "{js}");
    assert!(
        js.to_ascii_lowercase()
            .contains("content-type: text/javascript"),
        "{js}"
    );
    assert!(js.contains("class EditorSession"), "{js}");
    assert!(page.contains("<script src=\"bars.js\"></script>"), "{page}");
    let bars = get(addr, "/bars.js").await;
    assert!(bars.contains("function barFill"), "{bars}");
}

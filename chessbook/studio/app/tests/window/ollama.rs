//! An Ollama to test with: nothing is asked of the internet.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use sigil_chess::json::{Value, json};

/// Puts `PT ` before what it is asked for, as many times as it is told to, and
/// then only fails. It thinks for a second of what says `Slowly`. Its address is in the settings of `folder`, which goes away
/// with the test.
pub struct Ollama {
    pub folder: PathBuf,
}

impl Ollama {
    pub fn new(name: &str, answers: usize) -> Ollama {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut left = answers;
            for stream in listener.incoming() {
                // One that was cancelled hangs up in the middle.
                let _ = stream.and_then(|stream| serve(stream, &mut left));
            }
        });
        let folder = std::env::temp_dir().join(format!("studio-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let config = json!({"provider": "ollama", "ollama": {"url": url, "model": "teste"}});
        std::fs::write(folder.join("translator.json"), config.to_string()).unwrap();
        Ollama { folder }
    }
}

impl Drop for Ollama {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn serve(stream: TcpStream, left: &mut usize) -> std::io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut first = String::new();
    stream.read_line(&mut first)?;
    let (mut line, mut length) = (String::new(), 0);
    while stream.read_line(&mut line)? > 2 {
        if let Some(size) = line.to_lowercase().strip_prefix("content-length:") {
            length = size.trim().parse().unwrap();
        }
        line.clear();
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    let (status, reply) = if first.contains("/api/tags") {
        ("200 OK", json!({"models": [{"name": "teste"}]}))
    } else if *left == 0 {
        ("400 Bad Request", json!({"error": "cansou"}))
    } else {
        *left -= 1;
        let asked: Value = String::from_utf8(body).unwrap().parse().unwrap();
        let messages = asked["messages"].as_array().unwrap();
        let text = messages.last().unwrap()["content"].as_str().unwrap();
        if text.contains("Slowly") {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        ("200 OK", json!({"message": {"content": format!("PT {text}")}}))
    };
    let reply = reply.to_string();
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n", reply.len());
    write!(stream.get_mut(), "{head}Connection: close\r\n\r\n{reply}")
}

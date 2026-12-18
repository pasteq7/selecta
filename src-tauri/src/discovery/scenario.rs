//! Deterministic loopback provider stub for discovery unit tests; no live providers.
use super::*;
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::atomic::AtomicUsize,
};
pub struct Stub {
    pub base: String,
    pub mode: Arc<AtomicUsize>,
    pub requests: Arc<Mutex<Vec<Value>>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl Stub {
    pub fn start(audio: Vec<u8>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").map_err(err)?;
        listener.set_nonblocking(true).map_err(err)?;
        let base = format!("http://{}", listener.local_addr().map_err(err)?);
        let mode = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(vec![]));
        let stop = Arc::new(AtomicBool::new(false));
        let (m, r, s, b) = (mode.clone(), requests.clone(), stop.clone(), base.clone());
        let audio = Arc::new(audio);
        std::thread::spawn(move || {
            while !s.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let (m, r, b, a) = (m.clone(), r.clone(), b.clone(), audio.clone());
                        std::thread::spawn(move || {
                            let _ = respond(stream, m, r, &b, &a);
                        });
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
        });
        Ok(Self {
            base,
            mode,
            requests,
            stop,
        })
    }
}
fn respond(
    mut stream: TcpStream,
    mode: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<Value>>>,
    base: &str,
    audio: &[u8],
) -> Result<()> {
    // Windows accepted sockets can inherit the listener's nonblocking mode.
    // The per-connection worker deliberately uses blocking reads with a timeout.
    stream.set_nonblocking(false).map_err(err)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(err)?;
    let mut bytes = vec![];
    let mut buffer = [0; 8192];
    let (head, end) = loop {
        let n = stream.read(&mut buffer).map_err(err)?;
        if n == 0 {
            return Ok(());
        }
        bytes.extend_from_slice(&buffer[..n]);
        if let Some(at) = bytes.windows(4).position(|p| p == b"\r\n\r\n") {
            break (String::from_utf8_lossy(&bytes[..at]).to_string(), at + 4);
        }
        if bytes.len() > 65536 {
            return Err("Large HTTP header".into());
        }
    };
    let length = head
        .lines()
        .find_map(|l| {
            l.to_lowercase()
                .strip_prefix("content-length:")
                .and_then(|s| s.trim().parse::<usize>().ok())
        })
        .unwrap_or(0);
    if length > 5 * 1024 * 1024 {
        return Err("Large HTTP body".into());
    }
    while bytes.len() < end + length {
        let n = stream.read(&mut buffer).map_err(err)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
    }
    let path = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    let body: Value = serde_json::from_slice(&bytes[end..]).unwrap_or(Value::Null);
    requests
        .lock()
        .map_err(|e| e.to_string())?
        .push(json!({"path":path,"body":body}));
    let mut status = 200;
    let mut response = json!({"results":[]});
    let mut binary = None;
    if path.contains("/models") {
        response = json!({"data":[{"id":"stub-model"}],"models":[{"name":"stub-model"}]});
    } else if path.contains("/generate") {
        match mode.load(Ordering::Relaxed) {
            1 => {
                mode.store(0, Ordering::Relaxed);
                status = 429;
            }
            2 => {
                response =
                    json!({"output":[{"content":[{"type":"output_text","text":"{broken"}]}]});
            }
            3 => {
                std::thread::sleep(Duration::from_secs(2));
            }
            4 => status = 401,
            _ => (),
        }
        if response.get("output").is_none() {
            let prompt = body["input"]
                .as_str()
                .or_else(|| body["prompt"].as_str())
                .or_else(|| body["contents"][0]["parts"][0]["text"].as_str())
                .or_else(|| {
                    body["messages"]
                        .as_array()
                        .and_then(|m| m.last())
                        .and_then(|m| m["content"].as_str())
                })
                .unwrap_or("");
            let context: Value = prompt
                .split_once('\n')
                .and_then(|(_, json)| {
                    serde_json::from_str(json.split("\nAvoid prior").next().unwrap_or(json)).ok()
                })
                .unwrap_or(Value::Null);
            // Album scopes send seedAlbums; liked-only and playlist scopes send seedTracks.
            let owned = context["seedAlbums"]
                .as_array()
                .or(context["seedTracks"].as_array())
                .and_then(|a| a.last())
                .cloned()
                .unwrap_or(Value::Null);
            let connection = json!([{"ownedKey":owned["id"],"reason":"Spatial arrangements connect this release to your owned album."}]);
            let candidate = |title: &str| json!({"artist":"Stub Ensemble","title":title,"kind":"album","year":2026,"edition":null,"genre":"Ambient","connections":connection});
            let new = candidate("Northern Lights");
            let mut owned_candidate = candidate(
                owned
                    .get("album")
                    .unwrap_or(&owned["title"])
                    .as_str()
                    .unwrap_or(""),
            );
            owned_candidate["artist"] = owned["artist"].clone();
            owned_candidate["year"] = owned["year"].clone();
            let mut invalid = candidate("Unowned connection");
            invalid["connections"][0]["ownedKey"] = json!("invented");
            let track = |title: &str| json!({"artist":"Stub Ensemble","title":title,"album":"Northern Lights","kind":"track","year":2026,"edition":null,"genre":"Ambient","connections":connection});
            let result = if prompt.contains("Return JSON {\"explanation\"") {
                json!({"explanation":"A grounded test explanation using the reviewed owned album."})
            } else if prompt.contains("Return only individual tracks") {
                json!({"records":[track("First Light"),track("Quiet Hours"),track("Slow Tide"),track("Glass Harbour"),track("Low Orbit"),candidate("Northern Lights")]})
            } else {
                json!({"records":[new,new,owned_candidate,invalid,candidate("No Clip")]})
            };
            let text = result.to_string();
            response = if path.starts_with("/openai/") {
                json!({"output":[{"content":[{"type":"output_text","text":text}]}],"usage":{"input_tokens":100,"output_tokens":30,"total_tokens":130,"input_tokens_details":{"cached_tokens":20},"output_tokens_details":{"reasoning_tokens":5}}})
            } else if path.starts_with("/gemini/") {
                json!({"candidates":[{"content":{"parts":[{"text":text}]}}],"usageMetadata":{"promptTokenCount":100,"candidatesTokenCount":30,"totalTokenCount":135,"thoughtsTokenCount":5}})
            } else if path.starts_with("/anthropic/") {
                json!({"content":[{"type":"thinking","thinking":""},{"type":"text","text":text}],"stop_reason":"end_turn","usage":{"input_tokens":100,"output_tokens":30,"cache_read_input_tokens":20}})
            } else if !path.starts_with("/ollama/") {
                // OpenAI-compatible chat completions; one provider fences its JSON.
                let content = if path.starts_with("/deepseek/") {
                    format!("```json\n{text}\n```")
                } else {
                    text
                };
                json!({"choices":[{"message":{"role":"assistant","content":content},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":30,"total_tokens":130}})
            } else {
                json!({"response":text,"prompt_eval_count":100,"eval_count":30})
            };
        }
    } else if path.starts_with("/search?") {
        if mode.load(Ordering::Relaxed) == 6 {
            mode.store(0, Ordering::Relaxed);
            return Ok(());
        }
        if (path.contains("Broken+Lookup") || path.contains("Broken%20Lookup"))
            && mode.load(Ordering::Relaxed) == 5
        {
            status = 503;
        }
        if path.contains("First+Light") || path.contains("First%20Light") {
            response = json!({"results":[{"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"First Light","releaseDate":"2026-01-01","trackId":1231,"collectionId":123,"trackViewUrl":"https://music.apple.com/us/album/northern-lights/123?i=1231","previewUrl":format!("{base}/preview/123"),"artworkUrl100":format!("{base}/artwork/123")}]});
        } else if path.contains("Northern+Lights") || path.contains("Northern%20Lights") {
            response = json!({"results":[{"artistName":"Stub Ensemble","collectionName":"Northern Lights","releaseDate":"2026-01-01","collectionId":123,"collectionViewUrl":"https://music.apple.com/us/album/northern-lights/123","artworkUrl100":format!("{base}/artwork/123")}]});
        }
    } else if path.starts_with("/lookup?") {
        response = json!({"results":[
            {"artistName":"Other Artist","collectionName":"Northern Lights","trackId":999,"collectionId":999,"trackName":"Wrong release","previewUrl":format!("{base}/preview/wrong")},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"First Light","trackId":1231,"trackNumber":1,"collectionId":123,"previewUrl":format!("{base}/preview/123")},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"Second Light","trackId":1232,"trackNumber":2,"collectionId":123,"previewUrl":format!("{base}/preview/124")},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights","trackName":"Quiet End","trackId":1233,"trackNumber":3,"collectionId":123},
            {"artistName":"Stub Ensemble","collectionName":"Northern Lights (Deluxe)","trackName":"Wrong edition","trackId":1234,"collectionId":123,"previewUrl":format!("{base}/preview/125")}
        ]});
    } else if path.starts_with("/deezer/artist/77/albums") {
        // A followed artist: later checks (mode 7) list a new album, an old reissue, a new single
        // and a new edition of an album already known.
        let day = super::timestamp() as i64 / 86_400;
        let today = super::follow::civil(day);
        let mut data = vec![
            json!({"id":7701,"title":"Old Album","record_type":"album","release_date":"2001-03-01"}),
            json!({"id":7702,"title":"Old Single","record_type":"single","release_date":"2003-03-01"}),
        ];
        if mode.load(Ordering::Relaxed) == 7 {
            data.extend([
                json!({"id":7703,"title":"New Album","record_type":"album","release_date":today}),
                json!({"id":7704,"title":"Lost Tapes","record_type":"album","release_date":"1998-01-01"}),
                json!({"id":7705,"title":"New Single","record_type":"single","release_date":today}),
                json!({"id":7706,"title":"Old Album (Deluxe Edition)","record_type":"album","release_date":today}),
                json!({"id":7707,"title":"Next Album","record_type":"album","release_date":super::follow::civil(day + 30)}),
            ]);
        }
        response = json!({ "data": data });
    } else if path.starts_with("/deezer/search/artist?") {
        response = json!({"data":[
            {"id":78,"name":"Stub Band Tribute","nb_fan":99},
            {"id":77,"name":"Stub Band","nb_fan":10}
        ]});
    } else if path.starts_with("/deezer/track/9001") {
        response = json!({"id":9001,"title":"Real Track","artist":{"name":"Stub Ensemble"},"album":{"id":9000,"title":"Deezer Only"},"preview":format!("{base}/preview/9001")});
    } else if path.starts_with("/deezer/album/9000/tracks") {
        response = json!({"data":[{"id":9001,"title":"Real Track","rank":400000,"artist":{"name":"Stub Ensemble"},"preview":format!("{base}/preview/9000")},{"id":9002,"title":"Another Track","rank":900000,"artist":{"name":"Stub Ensemble"},"preview":format!("{base}/preview/9002")}],"total":2});
    } else if path.starts_with("/deezer/album/9000") {
        response = json!({"id":9000,"title":"Deezer Only","artist":{"name":"Stub Ensemble"}});
    } else if path.starts_with("/deezer/search?") {
        response = json!({"data":[]});
        if (path.contains("Broken+Lookup") || path.contains("Broken%20Lookup"))
            && mode.load(Ordering::Relaxed) == 5
        {
            status = 503;
        }
        if path.contains("Deezer+Only") || path.contains("Deezer%20Only") {
            response = json!({"data":[{"id":9001,"title":"Real Track","artist":{"name":"Stub Ensemble"},"album":{"id":9000,"title":"Deezer Only","cover_medium":format!("{base}/artwork/9000")},"preview":format!("{base}/preview/9000")}]});
        }
    } else if path.starts_with("/sharing/") {
        let data = json!({"props":{"pageProps":{"pageData":{"entityData":{"type":"album","artistName":"Stub Ensemble","title":"Northern Lights"},"sections":[{"links":[{"platform":"amazonMusic","url":"https://music.amazon.fr/albums/B000000001"}]}]}}}});
        binary = Some(format!("<script id=\"__NEXT_DATA__\">{data}</script>").into_bytes());
    } else if path.starts_with("/preview/") {
        binary = Some(audio.to_vec());
    } else if path.starts_with("/artwork/") {
        binary = Some(library::fixtures::cover(7)?);
    }
    let out = binary.unwrap_or_else(|| response.to_string().into_bytes());
    let header=format!("HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n",out.len());
    stream.write_all(header.as_bytes()).map_err(err)?;
    stream.write_all(&out).map_err(err)
}

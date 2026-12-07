use super::*;
pub fn local_url(raw: &str) -> Result<tauri::Url> {
    let u = tauri::Url::parse(raw).map_err(err)?;
    if !["http", "https"].contains(&u.scheme())
        || !matches!(
            u.host_str(),
            Some("127.0.0.1" | "localhost" | "[::1]" | "::1")
        )
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || u.path() != "/"
    {
        return Err(
            "Local providers must use a loopback HTTP/HTTPS origin without credentials or paths"
                .into(),
        );
    }
    Ok(u)
}
fn schema() -> Value {
    let nullable = |kind: &str| json!({"type":[kind,"null"]});
    json!({"type":"object","additionalProperties":false,"required":["records"],"properties":{"records":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["artist","title","album","kind","year","edition","genre","connections","keyTrack","altArtist"],"properties":{"album":nullable("string"),"keyTrack":nullable("string"),"altArtist":nullable("string"),"artist":{"type":"string"},"title":{"type":"string"},"kind":{"type":"string","enum":["album","ep","track"]},"year":nullable("integer"),"edition":nullable("string"),"genre":{"type":"string"},"connections":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["ownedKey","reason"],"properties":{"ownedKey":{"type":"string"},"reason":{"type":"string"}}}}}}}}})
}
fn memory_schema() -> Value {
    let nullable = |kind: &str| json!({"type":[kind,"null"]});
    json!({"type":"object","additionalProperties":false,"required":["records"],"properties":{"records":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["artist","title","album","kind","year","genre","reason","altArtist"],"properties":{"altArtist":nullable("string"),"artist":{"type":"string"},"title":{"type":"string"},"album":{"type":"string"},"kind":{"type":"string","enum":["track"]},"year":nullable("integer"),"genre":{"type":"string"},"reason":{"type":"string"}}}}}})
}
pub fn usage(p: Provider, v: &Value) -> Usage {
    match p.dialect() {
        Dialect::Responses => Usage {
            input: v["usage"]["input_tokens"].as_u64(),
            output: v["usage"]["output_tokens"].as_u64(),
            total: v["usage"]["total_tokens"].as_u64(),
            cached: v["usage"]["input_tokens_details"]["cached_tokens"].as_u64(),
            reasoning: v["usage"]["output_tokens_details"]["reasoning_tokens"].as_u64(),
        },
        Dialect::Gemini => Usage {
            input: v["usageMetadata"]["promptTokenCount"].as_u64(),
            output: v["usageMetadata"]["candidatesTokenCount"].as_u64(),
            total: v["usageMetadata"]["totalTokenCount"].as_u64(),
            cached: v["usageMetadata"]["cachedContentTokenCount"].as_u64(),
            reasoning: v["usageMetadata"]["thoughtsTokenCount"].as_u64(),
        },
        Dialect::Ollama => Usage {
            input: v["prompt_eval_count"].as_u64(),
            output: v["eval_count"].as_u64(),
            ..Default::default()
        },
        Dialect::Anthropic => {
            let u = &v["usage"];
            let input = u["input_tokens"].as_u64();
            let output = u["output_tokens"].as_u64();
            Usage {
                input,
                output,
                total: input.zip(output).map(|(i, o)| {
                    i + o
                        + u["cache_read_input_tokens"].as_u64().unwrap_or(0)
                        + u["cache_creation_input_tokens"].as_u64().unwrap_or(0)
                }),
                cached: u["cache_read_input_tokens"].as_u64(),
                reasoning: None,
            }
        }
        Dialect::Chat => {
            let u = &v["usage"];
            Usage {
                input: u["prompt_tokens"].as_u64(),
                output: u["completion_tokens"].as_u64(),
                total: u["total_tokens"].as_u64(),
                cached: u["prompt_tokens_details"]["cached_tokens"]
                    .as_u64()
                    .or_else(|| u["prompt_cache_hit_tokens"].as_u64()),
                reasoning: u["completion_tokens_details"]["reasoning_tokens"].as_u64(),
            }
        }
    }
}
/// Drops a Markdown code fence some models wrap around JSON despite JSON mode.
fn unfence(text: &str) -> String {
    let t = text.trim();
    t.strip_prefix("```")
        .and_then(|rest| rest.strip_suffix("```"))
        .map(|inner| inner.trim_start_matches("json").trim().to_owned())
        .unwrap_or_else(|| t.to_owned())
}
pub fn content(p: Provider, v: &Value) -> Result<String> {
    match p.dialect() {
        Dialect::Anthropic if v["stop_reason"] == "refusal" => {
            return Err("Provider declined this request".into())
        }
        Dialect::Anthropic if v["stop_reason"] == "max_tokens" => {
            return Err("Provider response was cut off at its output limit".into())
        }
        Dialect::Chat if v["choices"][0]["message"]["refusal"].is_string() => {
            return Err("Provider declined this request".into())
        }
        Dialect::Chat if v["choices"][0]["finish_reason"] == "length" => {
            return Err("Provider response was cut off at its output limit".into())
        }
        _ => (),
    }
    let result = match p.dialect() {
        Dialect::Responses => v["output"].as_array().map(|a| {
            a.iter()
                .filter_map(|m| m["content"].as_array())
                .flatten()
                .filter(|c| c["type"] == "output_text")
                .filter_map(|c| c["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        }),
        Dialect::Gemini => v["candidates"][0]["content"]["parts"].as_array().map(|a| {
            a.iter()
                .filter(|p| p["thought"] != true)
                .filter_map(|p| p["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        }),
        Dialect::Ollama => v["response"].as_str().map(str::to_owned),
        Dialect::Anthropic => v["content"].as_array().map(|a| {
            a.iter()
                .filter(|c| c["type"] == "text")
                .filter_map(|c| c["text"].as_str())
                .collect::<Vec<_>>()
                .join("")
        }),
        Dialect::Chat => {
            let content = &v["choices"][0]["message"]["content"];
            content.as_str().map(unfence).or_else(|| {
                content.as_array().map(|a| {
                    unfence(
                        &a.iter()
                            .filter(|c| c["type"] == "text")
                            .filter_map(|c| c["text"].as_str())
                            .collect::<Vec<_>>()
                            .join(""),
                    )
                })
            })
        }
    };
    result.filter(|s| !s.trim().is_empty()).ok_or(
        "Provider returned no usable output (possibly refusal or incomplete response)".into(),
    )
}
/// Rewrites `"type": [kind, "null"]` as `anyOf`, the form Anthropic structured outputs document.
fn any_of(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (k, v) in map {
                if k == "type" && v.is_array() {
                    let kinds = v.as_array().into_iter().flatten();
                    out.insert(
                        "anyOf".into(),
                        Value::Array(kinds.map(|t| json!({"type": t})).collect()),
                    );
                } else {
                    out.insert(k.clone(), any_of(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(a) => Value::Array(a.iter().map(any_of).collect()),
        other => other.clone(),
    }
}
/// Chat-completions providers that enforce a JSON schema; the rest get JSON mode plus the schema in the prompt.
fn strict_schema(p: Provider) -> bool {
    !matches!(p, Provider::Groq | Provider::Deepseek)
}
/// The generation request body in the provider's own wire format.
pub fn body(p: Provider, model: &str, prompt: &str, schema: &Value) -> Value {
    match p.dialect() {
        Dialect::Responses => {
            json!({"model":model,"input":prompt,"store":false,"max_output_tokens":8192,"text":{"format":{"type":"json_schema","name":"selecta_music","strict":true,"schema":schema}}})
        }
        Dialect::Gemini => {
            json!({"contents":[{"role":"user","parts":[{"text":prompt}]}],"generationConfig":{"responseMimeType":"application/json","responseJsonSchema":schema}})
        }
        Dialect::Ollama => {
            json!({"model":model,"prompt":prompt,"format":schema,"stream":false})
        }
        Dialect::Anthropic => {
            json!({"model":model,"max_tokens":16000,"messages":[{"role":"user","content":prompt}],"output_config":{"format":{"type":"json_schema","schema":any_of(schema)}}})
        }
        Dialect::Chat => {
            let mut body = if strict_schema(p) {
                json!({"model":model,"messages":[{"role":"user","content":prompt}],"response_format":{"type":"json_schema","json_schema":{"name":"selecta_music","strict":true,"schema":schema}}})
            } else {
                let system = format!(
                    "Reply with a single JSON object, no prose, matching this JSON schema: {schema}"
                );
                json!({"model":model,"messages":[{"role":"system","content":system},{"role":"user","content":prompt}],"response_format":{"type":"json_object"}})
            };
            if p == Provider::Openrouter {
                // Route only to upstreams that honour response_format.
                body["provider"] = json!({"require_parameters": true});
            }
            body
        }
    }
}
impl Service {
    pub(super) async fn interrupted(&self, cancel: &AtomicBool) {
        while self.cancelled(cancel).is_ok() {
            tokio::time::sleep(Duration::from_millis(40)).await;
        }
    }
    pub(super) async fn request(
        &self,
        request: reqwest::RequestBuilder,
        cancel: &AtomicBool,
        max: usize,
    ) -> Result<(u16, Vec<u8>)> {
        self.cancelled(cancel)?;
        let mut response = tokio::select! {r=request.send()=>r.map_err(|e|Error::network(if self.test_base.is_some(){format!("Test transport failed: {e:?}").chars().take(1024).collect()}else if e.is_timeout(){"Provider request timed out".to_owned()}else{"Provider transport/TLS failed".to_owned()}))?,_=self.interrupted(cancel)=>return Err("Cancelled".into())};
        let code = response.status().as_u16();
        if response.content_length().is_some_and(|n| n > max as u64) {
            return Err("Provider response exceeded its size limit".into());
        }
        let mut out = vec![];
        loop {
            let chunk = tokio::select! {r=response.chunk()=>r.map_err(|_|Error::network("Provider response could not be read"))?,_=self.interrupted(cancel)=>return Err("Cancelled".into())};
            let Some(chunk) = chunk else { break };
            if out.len() + chunk.len() > max {
                return Err("Provider response exceeded its size limit".into());
            }
            out.extend_from_slice(&chunk);
        }
        self.cancelled(cancel)?;
        Ok((code, out))
    }
    fn endpoint(&self, p: Provider, config: &Config, generate: bool) -> Result<String> {
        if let Some(base) = &self.test_base {
            return Ok(format!(
                "{base}/{}/{}",
                p.key(),
                if generate { "generate" } else { "models" }
            ));
        }
        Ok(match p {
            Provider::Openai => format!(
                "https://api.openai.com/v1/{}",
                if generate { "responses" } else { "models" }
            ),
            Provider::Anthropic => if generate {
                "https://api.anthropic.com/v1/messages"
            } else {
                "https://api.anthropic.com/v1/models?limit=100"
            }
            .into(),
            Provider::Openrouter
            | Provider::Mistral
            | Provider::Groq
            | Provider::Deepseek
            | Provider::Xai
            | Provider::Lmstudio => {
                let base = match p {
                    Provider::Openrouter => "https://openrouter.ai/api/v1".to_owned(),
                    Provider::Mistral => "https://api.mistral.ai/v1".to_owned(),
                    Provider::Groq => "https://api.groq.com/openai/v1".to_owned(),
                    Provider::Deepseek => "https://api.deepseek.com".to_owned(),
                    Provider::Xai => "https://api.x.ai/v1".to_owned(),
                    _ => format!(
                        "{}/v1",
                        local_url(&config.ollama_url)?
                            .as_str()
                            .trim_end_matches('/')
                    ),
                };
                format!(
                    "{base}/{}",
                    if generate {
                        "chat/completions"
                    } else {
                        "models"
                    }
                )
            }
            Provider::Gemini => {
                if generate {
                    let model = config.model.trim_start_matches("models/");
                    if model.contains('/') || model.contains(':') {
                        return Err("Use a Gemini model ID without a path".into());
                    }
                    format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent")
                } else {
                    "https://generativelanguage.googleapis.com/v1beta/models".into()
                }
            }
            Provider::Ollama => format!(
                "{}/api/{}",
                local_url(&config.ollama_url)?
                    .as_str()
                    .trim_end_matches('/'),
                if generate { "generate" } else { "tags" }
            ),
        })
    }
    fn authenticate(
        &self,
        p: Provider,
        request: reqwest::RequestBuilder,
    ) -> Result<reqwest::RequestBuilder> {
        if p.local() {
            return Ok(request);
        }
        let key = self
            .credential(p)?
            .ok_or("Configure this provider's API key in Settings")?;
        Ok(match p.dialect() {
            Dialect::Gemini => request.header("x-goog-api-key", key),
            Dialect::Anthropic => request
                .header("x-api-key", key)
                .header("anthropic-version", "2026-10-21"),
            _ => request.bearer_auth(key),
        })
    }
    pub fn check(self: &Arc<Self>, p: Provider) -> Result<u64> {
        let config = self.config(p)?;
        let (id, cancel) = self.start_job("connection", p, config.model.clone())?;
        let s = self.clone();
        tauri::async_runtime::spawn(async move {
            let began = Instant::now();
            let result=async{let url=s.endpoint(p,&config,false)?;let req=s.authenticate(p,s.client.get(url))?;let (code,bytes)=s.request(req,&cancel,2*1024*1024).await?;if !(200..300).contains(&code){return Err(format!("Connection check failed: HTTP {code}. Check provider credentials, model access and service availability."));}let value:Value=serde_json::from_slice(&bytes).map_err(|_|"Invalid provider model-list response")?;let list=match p.dialect(){Dialect::Responses|Dialect::Anthropic|Dialect::Chat=>value["data"].as_array().map(|a|a.iter().filter_map(|m|m["id"].as_str()).map(str::to_owned).collect::<Vec<_>>()),Dialect::Gemini|Dialect::Ollama=>value["models"].as_array().map(|a|a.iter().filter_map(|m|m["name"].as_str()).map(str::to_owned).collect::<Vec<_>>())}.ok_or("Provider did not return a model list")?;Ok::<_,String>(list)}.await;
            s.update(id, |j| {
                j.elapsed_ms = began.elapsed().as_secs_f64() * 1000.;
                j.attempts = 1;
                match result {
                    Ok(list) => {
                        j.state = "success".into();
                        j.detail = format!(
                            "Connected. Models (first 50): {}",
                            list.into_iter().take(50).collect::<Vec<_>>().join(", ")
                        );
                    }
                    Err(e) => {
                        j.state = if cancel.load(Ordering::Relaxed) {
                            "cancelled"
                        } else {
                            "failed"
                        }
                        .into();
                        j.error = Some(e);
                    }
                }
            });
        });
        Ok(id)
    }
    pub fn generate(
        self: &Arc<Self>,
        context_id: u64,
        fresh: bool,
        explain: Option<String>,
    ) -> Result<u64> {
        let context = self.current_context(context_id)?;
        let config = self.config(context.provider)?;
        if !context.provider.local() && self.credential(context.provider)?.is_none() {
            return Err("Configure the provider key first".into());
        }
        self.cancel_generation();
        let (id, cancel) = self.start_job(
            if explain.is_some() {
                "explanation"
            } else {
                "generation"
            },
            context.provider,
            context.model.clone(),
        )?;
        self.data()?.active_generation = Some(id);
        let service = self.clone();
        let recommend = explain.is_none();
        tauri::async_runtime::spawn(async move {
            let began = Instant::now();
            let result = service
                .perform_generation(id, &context, &config, fresh, explain, &cancel)
                .await;
            let succeeded = result.is_ok();
            service.update(id, |j| {
                j.elapsed_ms = began.elapsed().as_secs_f64() * 1000.;
                if let Err(e) = result {
                    j.state = if cancel.load(Ordering::Relaxed) {
                        "cancelled"
                    } else {
                        "failed"
                    }
                    .into();
                    j.error = Some(e.to_string());
                }
            });
            if succeeded && recommend && !cancel.load(Ordering::Relaxed) {
                let ids = service
                    .jobs()
                    .ok()
                    .and_then(|jobs| jobs.into_iter().find(|j| j.id == id))
                    .map(|j| j.result_ids)
                    .unwrap_or_default();
                if !ids.is_empty() {
                    if let Err(e) = service.hydrate(ids, false) {
                        service.update(id, |j| {
                            j.detail = format!("Records ready. Catalog lookup could not start: {e}")
                        });
                    }
                }
            }
        });
        Ok(id)
    }
    async fn perform_generation(
        &self,
        id: u64,
        c: &Context,
        config: &Config,
        fresh: bool,
        explain: Option<String>,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let mut prompt = c.prompt.clone();
        if fresh {
            let db = self.lib.connect()?;
            let mut stmt=db.prepare("SELECT json FROM discovery_records WHERE context_hash=? ORDER BY created DESC LIMIT 1000").map_err(err)?;
            let prior = stmt
                .query_map([&c.hash], |r| r.get::<_, String>(0))
                .map_err(err)?
                .collect::<std::result::Result<Vec<_>, _>>()
                .map_err(err)?;
            let avoid=prior.into_iter().filter_map(|s|serde_json::from_str::<Record>(&s).ok()).map(|r|json!({"artist":r.candidate.artist,"title":r.candidate.title,"kind":r.candidate.kind,"year":r.candidate.year,"edition":r.candidate.edition})).collect::<Vec<_>>();
            prompt.push_str(&format!(
                "\nAvoid prior results: {}",
                serde_json::to_string(&avoid).map_err(err)?
            ));
        }
        if let Some(record_id) = &explain {
            let record = self.record(record_id)?;
            prompt.push_str(&format!("\nExplain this candidate's connections to the supplied seedAlbums; do not invent listening history: {}. Return JSON {{\"explanation\":\"...\"}}",serde_json::to_string(&record.candidate).map_err(err)?));
        }
        let cache_key = hash(&format!("{}|{}|{prompt}", c.provider.key(), c.model));
        if !fresh && explain.is_none() {
            let cached: Option<(String, i64)> = self
                .lib
                .connect()?
                .query_row(
                    "SELECT json,created FROM discovery_cache WHERE key=?",
                    [&cache_key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(err)?;
            if let Some((raw, created)) = cached {
                if timestamp().saturating_sub(created as u64) < 86400 {
                    let value: Value = serde_json::from_str(&raw).map_err(err)?;
                    let (records, counts) = self.filter(c, &value, false)?;
                    let ids = records.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
                    self.update(id,|j|{j.state="success".into();j.cached=true;j.result_ids=ids;j.counts=counts;j.detail="Cached result, re-filtered against current ownership/shelves. No provider request.".into();});
                    return Ok(());
                }
            }
        }
        let output_schema = if explain.is_some() {
            json!({"type":"object","additionalProperties":false,"required":["explanation"],"properties":{"explanation":{"type":"string"}}})
        } else if c.scope.memory.is_some() {
            memory_schema()
        } else {
            schema()
        };
        let body = body(c.provider, &c.model, &prompt, &output_schema);
        let mut response = None;
        for attempt in 1..=3 {
            self.cancelled(cancel)?;
            self.update(id, |j| {
                j.state = "running".into();
                j.attempts = attempt;
            });
            let req = self.authenticate(
                c.provider,
                self.client
                    .post(self.endpoint(c.provider, config, true)?)
                    .json(&body),
            )?;
            let (code, bytes) = self.request(req, cancel, 2 * 1024 * 1024).await?;
            if (code == 429 || code >= 500) && attempt < 3 {
                self.update(id, |j| {
                    j.state = "retrying".into();
                    j.detail = format!("HTTP {code}; bounded retry delay");
                });
                tokio::select! {_=tokio::time::sleep(Duration::from_secs(u64::from(attempt)))=>(),_=self.interrupted(cancel)=>return Err("Cancelled".into())}
                continue;
            }
            if !(200..300).contains(&code) {
                return Err(format!(
                    "Generation failed: HTTP {code}. No fallback provider was called."
                )
                .into());
            }
            response = Some(
                serde_json::from_slice::<Value>(&bytes)
                    .map_err(|_| "Provider returned invalid JSON")?,
            );
            break;
        }
        let response = response.ok_or("No provider response")?;
        let usage = usage(c.provider, &response);
        self.update(id, |j| j.usage = usage.clone());
        let text = content(c.provider, &response)?;
        let text = self.redact(c.provider, &text);
        let detail = json!({"prompt":prompt,"rawResponse":text,"reportedUsage":usage});
        self.cache(&format!("job:{id}"), &detail)?;
        self.update(id, |j| j.usage = usage);
        self.cancelled(cancel)?;
        self.current_context(c.id)?;
        if explain.is_some() {
            let value: Value =
                serde_json::from_str(&text).map_err(|_| "Invalid explanation JSON")?;
            let explanation = value["explanation"]
                .as_str()
                .filter(|s| s.len() <= 16000)
                .ok_or("Invalid explanation")?;
            self.update(id, |j| {
                j.state = "success".into();
                j.detail = explanation.to_owned();
            });
            return Ok(());
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| "Generated content did not match the JSON contract")?;
        let (records, counts) = self.filter(c, &value, true)?;
        for r in &records {
            self.cancelled(cancel)?;
            self.store_record(r)?;
        }
        self.cache(&cache_key, &value)?;
        let ids = records.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        self.update(id, |j| {
            j.state = "success".into();
            j.result_ids = ids;
            j.counts = counts;
            j.detail = "Records ready. Matching catalog clips and artwork…".into();
        });
        Ok(())
    }
    pub fn job_detail(&self, id: u64, offset: usize) -> Result<Value> {
        if offset > 8 * 1024 * 1024 {
            return Err("Inspection offset too large".into());
        }
        let raw: Option<String> = self
            .lib
            .connect()?
            .query_row(
                "SELECT json FROM discovery_cache WHERE key=?",
                [format!("job:{id}")],
                |r| r.get(0),
            )
            .optional()
            .map_err(err)?;
        let v: Value = raw
            .map(|s| serde_json::from_str(&s).unwrap_or(Value::Null))
            .unwrap_or(Value::Null);
        let prompt = v["prompt"].as_str().unwrap_or("");
        let response = v["rawResponse"].as_str().unwrap_or("");
        Ok(
            json!({"prompt":prompt.chars().skip(offset).take(8192).collect::<String>(),"response":response.chars().skip(offset).take(8192).collect::<String>(),"promptCharacters":prompt.chars().count(),"responseCharacters":response.chars().count()}),
        )
    }
}

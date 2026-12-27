//! Documented presentation reads and bounded, independently rendered thumbnails.
use super::*;
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};

const MAX_THUMBNAIL_EDGE: u32 = 2048;

pub(super) struct ThumbnailService {
    sender: SyncSender<ThumbnailJob>,
}
struct ThumbnailJob {
    request: Request,
    fonts: WorkspaceFonts,
    slide: Slide,
    edge: u32,
    format: image::ImageFormat,
}
impl ThumbnailService {
    pub(super) fn new() -> Self {
        // One renderer, one active job and at most two queued requests. Neither
        // decode/encoding nor a slow thumbnail client holds the command listener.
        let (sender, receiver) = sync_channel::<ThumbnailJob>(2);
        thread::spawn(move || {
            let mut renderer = None;
            while let Ok(job) = receiver.recv() {
                let ThumbnailJob {
                    request,
                    fonts,
                    slide,
                    edge,
                    format,
                } = job;
                let renderer = renderer.get_or_insert_with(presenter_render::Renderer::default);
                renderer.set_workspace_fonts(fonts);
                match thumbnail(renderer, &slide, edge, format) {
                    Ok(bytes) => {
                        let mime = if format == image::ImageFormat::Png {
                            "image/png"
                        } else {
                            "image/jpeg"
                        };
                        let _ = request.respond(
                            Response::from_data(bytes)
                                .with_header(Header::from_bytes("Content-Type", mime).unwrap())
                                .with_header(
                                    Header::from_bytes("Cache-Control", "no-store").unwrap(),
                                )
                                .with_header(
                                    Header::from_bytes("X-Content-Type-Options", "nosniff")
                                        .unwrap(),
                                ),
                        );
                    }
                    Err(error) => respond(request, 422, json!({"error":error.to_string()})),
                }
            }
        });
        Self { sender }
    }
    fn submit(&self, job: ThumbnailJob) {
        match self.sender.try_send(job) {
            Ok(()) => {}
            Err(TrySendError::Full(job)) => respond(
                job.request,
                503,
                json!({"error":"Thumbnail queue is full; retry later"}),
            ),
            Err(TrySendError::Disconnected(job)) => respond(
                job.request,
                503,
                json!({"error":"Thumbnail renderer is unavailable"}),
            ),
        }
    }
}

fn groups(presentation: &Presentation) -> Vec<(&str, Vec<&Slide>)> {
    if let Some(arrangement) = presentation
        .selected_arrangement
        .as_ref()
        .and_then(|id| presentation.arrangements.iter().find(|a| &a.id == id))
    {
        arrangement
            .groups
            .iter()
            .map(|group| {
                (
                    group.as_str(),
                    presentation
                        .slides
                        .iter()
                        .filter(move |slide| &slide.group == group)
                        .collect(),
                )
            })
            .filter(|(_, slides): &(&str, Vec<&Slide>)| !slides.is_empty())
            .collect()
    } else {
        let mut groups: Vec<(&str, Vec<&Slide>)> = vec![];
        for slide in &presentation.slides {
            if groups.last().is_none_or(|(name, _)| *name != slide.group) {
                groups.push((&slide.group, vec![]));
            }
            groups.last_mut().unwrap().1.push(slide);
        }
        groups
    }
}
pub(super) fn slides(presentation: &Presentation) -> Vec<&Slide> {
    groups(presentation)
        .into_iter()
        .flat_map(|(_, slides)| slides)
        .collect()
}

fn current_index(
    presentation: &Presentation,
    current: Option<&Slide>,
) -> Result<Option<usize>, ()> {
    let Some(current) = current else {
        return Ok(None);
    };
    let matches: Vec<_> = slides(presentation)
        .iter()
        .enumerate()
        .filter_map(|(index, slide)| (slide.id == current.id).then_some(index))
        .collect();
    match matches.as_slice() {
        [] => Ok(None),
        [index] => Ok(Some(*index)),
        _ => Err(()), // LiveState does not identify an occurrence of a repeated group.
    }
}

fn details(presentation: &Presentation, index: usize) -> Value {
    let groups: Vec<_> = groups(presentation)
        .into_iter()
        .map(|(name, slides)| {
            json!({"name":name,"color":unset_color(),"slides":slides.into_iter().map(|slide|json!({
                "enabled":true,"notes":slide.notes,"text":slide.plain_text(),
                "label":slide.name,"color":unset_color(),
                "size":{"width":slide.width.round() as u32,"height":slide.height.round() as u32}
            })).collect::<Vec<_>>()})
        })
        .collect();
    json!({"id":identifier(&presentation.id,&presentation.name,index),"name":presentation.name,
        "groups":groups,"has_timeline":false,"has_timeline_items":false,
        "presentation_path":presentation.source_path.as_deref().unwrap_or_default(),"destination":if presentation.announcement {"announcements"}else{"presentation"}})
}
fn unset_color() -> Value {
    // Group/slide label colors are not part of the current document model. An
    // unset transparent color avoids substituting the unrelated slide background.
    json!({"red":0.0,"green":0.0,"blue":0.0,"alpha":0.0})
}

pub(super) fn handle(request: Request, show: &SharedShow, url: &str) {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let parts: Vec<_> = path
        .trim_start_matches("/v1/presentation/")
        .split('/')
        .collect();
    if matches!(parts[0], "focused" | "focus" | "next" | "previous") {
        return respond(
            request,
            501,
            json!({"error":"Presentation focus is not implemented"}),
        );
    }
    if parts[0] == "slide_index" && parts.len() == 1 {
        let state = show.inner.lock().unwrap_or_else(|e| e.into_inner());
        let index = match state.active_presentation() {
            Some(presentation) => match current_index(presentation, state.live.current.as_ref()) {
                Ok(Some(index)) => Some(
                    json!({"index":index,"presentation_id":identifier(&presentation.id,&presentation.name,state.workspace.presentations.iter().position(|p|p.id==presentation.id).unwrap_or(0))}),
                ),
                Ok(None) => None,
                Err(()) => {
                    return respond(
                        request,
                        501,
                        json!({"error":"The active slide occurs more than once in its arrangement; its occurrence is not tracked"}),
                    );
                }
            },
            None => None,
        };
        drop(state);
        return respond(request, 200, json!({"presentation_index":index}));
    }
    let decoded = match percent_encoding::percent_decode_str(parts[0]).decode_utf8() {
        Ok(value) => value,
        Err(_) => {
            return respond(
                request,
                400,
                json!({"error":"Invalid presentation UUID encoding"}),
            );
        }
    };
    let state = show.inner.lock().unwrap_or_else(|e| e.into_inner());
    let presentation = if decoded == "active" {
        state.active_presentation()
    } else {
        state
            .workspace
            .presentations
            .iter()
            .find(|p| p.id == decoded)
    };
    let Some(presentation) = presentation else {
        return respond(
            request,
            404,
            json!({"error":"Presentation not found or no presentation is active"}),
        );
    };
    if parts.len() == 1 {
        let index = state
            .workspace
            .presentations
            .iter()
            .position(|p| p.id == presentation.id)
            .unwrap_or(0);
        let presentation = presentation.clone();
        drop(state);
        let value = details(&presentation, index);
        return respond(
            request,
            200,
            if decoded == "active" {
                json!({"presentation":value})
            } else {
                value
            },
        );
    }
    if parts.len() == 3 && parts[1] == "thumbnail" {
        let Ok(index) = parts[2].parse::<usize>() else {
            return respond(request, 400, json!({"error":"Invalid thumbnail index"}));
        };
        let ordered = slides(presentation);
        let Some(slide) = ordered.get(index).copied().cloned() else {
            return respond(
                request,
                404,
                json!({"error":"Thumbnail slide index out of range"}),
            );
        };
        let fonts = state.fonts.clone();
        drop(state);
        if slide
            .media
            .as_ref()
            .is_some_and(|m| m.kind != MediaKind::Image)
        {
            return respond(
                request,
                501,
                json!({"error":"Video/audio cue thumbnail decoding is not implemented"}),
            );
        }
        let accept = request
            .headers()
            .iter()
            .find(|h| h.field.equiv("Accept"))
            .map(|h| h.value.as_str());
        let (edge, format) = match thumbnail_options(query, accept) {
            Ok(options) => options,
            Err(error) => return respond(request, 400, json!({"error":error})),
        };
        return show.thumbnails.submit(ThumbnailJob {
            request,
            fonts,
            slide,
            edge,
            format,
        });
    }
    if parts.last() == Some(&"trigger") && matches!(parts.len(), 2 | 3) {
        let index = match parts[1] {
            "trigger" => 0,
            "next" | "previous" => match current_index(presentation, state.live.current.as_ref()) {
                Ok(current) => {
                    if parts[1] == "next" {
                        current.map(|i| i + 1).unwrap_or(0)
                    } else {
                        current.unwrap_or(0).saturating_sub(1)
                    }
                }
                Err(()) => {
                    return respond(
                        request,
                        501,
                        json!({"error":"Repeated arrangement occurrence is not tracked; trigger an explicit slide index"}),
                    );
                }
            },
            value => match value.parse() {
                Ok(index) => index,
                Err(_) => return respond(request, 400, json!({"error":"Invalid slide index"})),
            },
        };
        let ordered = slides(presentation);
        let index = match parts[1] {
            "trigger" | "next" => (index..ordered.len())
                .find(|&n| !ordered[n].behavior.disabled)
                .unwrap_or(ordered.len()),
            "previous" => (0..=index)
                .rev()
                .find(|&n| ordered.get(n).is_some_and(|s| !s.behavior.disabled))
                .unwrap_or(ordered.len()),
            _ => index,
        };
        let Some(slide) = ordered.get(index).copied().cloned() else {
            return respond(request, 404, json!({"error":"Slide index out of range"}));
        };
        if slide.behavior.disabled {
            drop(state);
            return respond(request, 409, json!({"error":"slide disabled"}));
        }
        let command = presentation.cue(
            &slide,
            ordered
                .iter()
                .skip(index + 1)
                .copied()
                .find(|s| !s.behavior.disabled),
        );
        drop(state);
        return respond_command(request, show.apply(command));
    }
    drop(state);
    respond(
        request,
        501,
        json!({"error":"This presentation operation is not implemented"}),
    );
}

fn thumbnail_options(
    query: &str,
    accept: Option<&str>,
) -> Result<(u32, image::ImageFormat), String> {
    let mut edge = None;
    let mut format = None;
    for component in query.split('&').filter(|s| !s.is_empty()) {
        let (key, value) = component.split_once('=').unwrap_or((component, ""));
        let key = percent_encoding::percent_decode_str(key)
            .decode_utf8()
            .map_err(|_| "Invalid query encoding")?;
        let value = percent_encoding::percent_decode_str(value)
            .decode_utf8()
            .map_err(|_| "Invalid query encoding")?;
        match key.as_ref() {
            "quality" => {
                if edge.is_some() {
                    return Err("Duplicate quality parameter".into());
                }
                let value = value
                    .parse::<u32>()
                    .map_err(|_| "Invalid thumbnail quality")?;
                if !(1..=MAX_THUMBNAIL_EDGE).contains(&value) {
                    return Err(format!(
                        "Thumbnail quality must be 1–{MAX_THUMBNAIL_EDGE} pixels"
                    ));
                }
                edge = Some(value);
            }
            "thumbnail_type" => {
                if format.is_some() {
                    return Err("Duplicate thumbnail_type parameter".into());
                }
                format = Some(match value.as_ref() {
                    "png" => image::ImageFormat::Png,
                    "jpeg" => image::ImageFormat::Jpeg,
                    _ => return Err("thumbnail_type must be png or jpeg".into()),
                });
            }
            _ => {}
        }
    }
    let format = match format {
        Some(format) => format,
        None => negotiate_image(accept)?,
    };
    Ok((edge.unwrap_or(400), format))
}

fn negotiate_image(accept: Option<&str>) -> Result<image::ImageFormat, String> {
    let Some(accept) = accept else {
        return Ok(image::ImageFormat::Jpeg);
    };
    if !accept.split(',').any(|range| {
        matches!(
            range
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .as_str(),
            "image/png" | "image/jpeg" | "image/*" | "*/*"
        )
    }) {
        // The official thumbnail documentation specifies JPEG when no supported
        // image format was selected in Accept (e.g. a client's JSON default).
        return Ok(image::ImageFormat::Jpeg);
    }
    let quality = |candidate: &str| {
        let mut chosen: Option<(u8, f32)> = None;
        for range in accept.split(',') {
            let mut parts = range.trim().split(';');
            let mime = parts.next().unwrap_or_default().trim();
            let specificity = if mime.eq_ignore_ascii_case(candidate) {
                2
            } else if mime.eq_ignore_ascii_case("image/*") {
                1
            } else if mime == "*/*" {
                0
            } else {
                continue;
            };
            let mut q = 1.0f32;
            for parameter in parts {
                if let Some(value) = parameter.trim().strip_prefix("q=") {
                    q = value
                        .parse::<f32>()
                        .ok()
                        .filter(|q| q.is_finite() && (0.0..=1.0).contains(q))
                        .unwrap_or(0.0);
                }
            }
            if chosen
                .is_none_or(|(s, previous)| specificity > s || (specificity == s && q > previous))
            {
                chosen = Some((specificity, q));
            }
        }
        chosen.map(|(_, q)| q).unwrap_or(0.0)
    };
    let png = quality("image/png");
    let jpeg = quality("image/jpeg");
    if png == 0.0 && jpeg == 0.0 {
        Err("Accept header allows neither image/png nor image/jpeg".into())
    } else if png > jpeg {
        Ok(image::ImageFormat::Png)
    } else {
        Ok(image::ImageFormat::Jpeg)
    }
}

fn thumbnail(
    renderer: &mut presenter_render::Renderer,
    slide: &Slide,
    edge: u32,
    format: image::ImageFormat,
) -> Result<Vec<u8>> {
    let mut slide = slide.clone();
    if let Some(media) = &slide.media {
        slide.objects.insert(
            0,
            SlideObject {
                builds: Default::default(),
                appearance: Default::default(),
                id: "api-media-background".into(),
                name: media.name.clone(),
                rect: Rect {
                    x: 0.0,
                    y: 0.0,
                    width: slide.width,
                    height: slide.height,
                },
                rotation: 0.0,
                visible: true,
                fill: None,
                content: ObjectContent::Image {
                    path: media.path.clone(),
                    opacity: 1.0,
                },
            },
        );
    }
    let factor = edge as f32 / slide.width.max(slide.height);
    let width = (slide.width * factor).round().max(1.0) as u32;
    let height = (slide.height * factor).round().max(1.0) as u32;
    let rgba = renderer.export_slide(&slide, width, height)?;
    let image = if format == image::ImageFormat::Jpeg {
        let mut rgb = image::RgbImage::new(width, height);
        for (source, dest) in rgba.pixels().zip(rgb.pixels_mut()) {
            for channel in 0..3 {
                dest[channel] = (u16::from(source[channel]) * u16::from(source[3]) / 255) as u8;
            }
        }
        image::DynamicImage::ImageRgb8(rgb)
    } else {
        image::DynamicImage::ImageRgba8(rgba)
    };
    let mut output = std::io::Cursor::new(Vec::new());
    image.write_to(&mut output, format)?;
    Ok(output.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace() -> Workspace {
        let mut first = Slide::text("Открытие", "Добро пожаловать", "Intro");
        first.id = "first-slide".into();
        first.width = 1600.0;
        first.height = 900.0;
        first.notes = "Speaker notes".into();
        let mut second = Slide::text("Verse", "Second line", "Verse");
        second.id = "second-slide".into();
        Workspace {
            presentations: vec![Presentation {
                copyright: Default::default(),
                announcement: false,
                id: "test-presentation".into(),
                name: "Служение / Sunday".into(),
                category: String::new(),
                slides: vec![first, second],
                arrangements: vec![],
                selected_arrangement: None,
                source_path: Some("/tmp/example.pro".into()),
            }],
            ..Default::default()
        }
    }
    fn get(url: &str) -> Value {
        crate::test_client()
            .get(url)
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    }
    fn assert_known_schema(value: &Value, schema: &Value) {
        if let Some(all) = schema["allOf"].as_array() {
            for part in all {
                assert_known_schema(value, part);
            }
        }
        if value.is_null() && schema["nullable"] == true {
            return;
        }
        match schema["type"].as_str() {
            Some("object") => {
                assert!(value.is_object(), "{value}");
                if let Some(required) = schema["required"].as_array() {
                    for name in required.iter().filter_map(Value::as_str) {
                        // The pinned official schema lists these without defining
                        // a property/type. Do not invent their proprietary meaning.
                        if matches!(name, "image" | "current_location") {
                            continue;
                        }
                        assert!(value.get(name).is_some(), "missing required {name}");
                    }
                }
                for (key, part) in schema["properties"].as_object().unwrap() {
                    if let Some(value) = value.get(key) {
                        assert_known_schema(value, part);
                    }
                }
            }
            Some("array") => {
                for entry in value.as_array().unwrap() {
                    assert_known_schema(entry, &schema["items"]);
                }
            }
            Some("string") => assert!(value.is_string()),
            Some("integer") => assert!(value.is_u64() || value.is_i64()),
            Some("number") => assert!(value.is_number()),
            Some("boolean" | "bool") => assert!(value.is_boolean()),
            _ => {}
        }
    }

    #[test]
    fn official_snapshot_detail_shape_active_envelope_and_slide_index() {
        let show = SharedShow::new(None).unwrap();
        show.set_workspace(workspace()).unwrap();
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let snapshot: Value =
            serde_json::from_str(include_str!("../spec/presentation-api.json")).unwrap();
        let details = get(&format!("{url}/v1/presentation/test-presentation"));
        let schema = &snapshot["paths"]["/v1/presentation/{uuid}"]["get"]["responses"]["200"]["content"]
            ["application/json"]["schema"];
        assert_known_schema(&details, schema);
        assert_eq!(details["id"]["uuid"], "test-presentation");
        assert_eq!(
            details["groups"][0]["slides"][0]["text"],
            "Добро пожаловать"
        );
        assert_eq!(details["groups"][0]["slides"][0]["size"]["width"], 1600);
        assert_eq!(
            get(&format!("{url}/v1/presentation/slide_index"))["presentation_index"],
            Value::Null
        );
        crate::test_client()
            .get(format!("{url}/v1/presentation/test-presentation/1/trigger"))
            .call()
            .unwrap();
        let active = get(&format!("{url}/v1/presentation/active"));
        assert_eq!(active["presentation"], details);
        assert_eq!(
            get(&format!("{url}/v1/presentation/active?chunked=false")),
            active
        );
        for (query, status) in [
            ("chunked=true", 501),
            ("chunked=invalid", 400),
            ("chunked=false&chunked=true", 400),
        ] {
            let result = crate::test_client()
                .get(format!("{url}/v1/presentation/active?{query}"))
                .call();
            assert!(matches!(result,Err(ureq::Error::StatusCode(code)) if code==status));
        }
        assert_known_schema(
            &active,
            &snapshot["paths"]["/v1/presentation/active"]["get"]["responses"]["200"]["content"]["application/json"]
                ["schema"],
        );
        let current = get(&format!("{url}/v1/presentation/slide_index"));
        assert_eq!(current["presentation_index"]["index"], 1);
        assert_known_schema(
            &current,
            &snapshot["paths"]["/v1/presentation/slide_index"]["get"]["responses"]["200"]["content"]
                ["application/json"]["schema"],
        );
        let unsupported = crate::test_client()
            .get(format!("{url}/v1/presentation/focused"))
            .call();
        assert!(matches!(unsupported, Err(ureq::Error::StatusCode(501))));
        let invalid = crate::test_client()
            .get(format!(
                "{url}/v1/presentation/test-presentation/0/extra/trigger"
            ))
            .call();
        assert!(matches!(invalid, Err(ureq::Error::StatusCode(501))));
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }

    #[test]
    fn selected_arrangement_details_thumbnail_indices_and_repeated_navigation() {
        let show = SharedShow::new(None).unwrap();
        let mut ws = workspace();
        ws.presentations[0].arrangements.push(Arrangement {
            id: "arrangement".into(),
            name: "Repeat".into(),
            groups: vec!["Verse".into(), "Intro".into(), "Verse".into()],
        });
        ws.presentations[0].selected_arrangement = Some("arrangement".into());
        show.set_workspace(ws).unwrap();
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let details = get(&format!("{url}/v1/presentation/test-presentation"));
        assert_eq!(
            details["groups"]
                .as_array()
                .unwrap()
                .iter()
                .map(|g| g["name"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["Verse", "Intro", "Verse"]
        );
        crate::test_client()
            .get(format!("{url}/v1/presentation/test-presentation/2/trigger"))
            .call()
            .unwrap();
        assert_eq!(show.snapshot().current.unwrap().id, "second-slide");
        for suffix in ["slide_index", "active/next/trigger"] {
            let result = crate::test_client()
                .get(format!("{url}/v1/presentation/{suffix}"))
                .call();
            assert!(matches!(result, Err(ureq::Error::StatusCode(501))));
        }
        crate::test_client()
            .get(format!("{url}/v1/presentation/active/1/trigger"))
            .call()
            .unwrap();
        assert_eq!(show.snapshot().current.unwrap().id, "first-slide");
        assert_eq!(
            get(&format!("{url}/v1/presentation/slide_index"))["presentation_index"]["index"],
            1
        );
        let mut adjacent = workspace().presentations.remove(0);
        adjacent.arrangements.push(Arrangement {
            id: "twice".into(),
            name: "Twice".into(),
            groups: vec!["Verse".into(), "Verse".into()],
        });
        adjacent.selected_arrangement = Some("twice".into());
        assert_eq!(
            super::details(&adjacent, 0)["groups"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }

    #[test]
    fn real_png_jpeg_portrait_dimensions_format_precedence_and_missing_image_error() {
        let show = SharedShow::new(None).unwrap();
        let mut ws = workspace();
        let slide = &mut ws.presentations[0].slides[0];
        slide.objects.clear();
        slide.width = 900.0;
        slide.height = 1600.0;
        slide.background = [220, 40, 10, 255];
        show.set_workspace(ws.clone()).unwrap();
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!(
            "http://{}/v1/presentation/test-presentation/thumbnail/0",
            server.address
        );
        for (query, accept, mime, dimensions) in [
            ("", None, "image/jpeg", (225, 400)),
            ("?quality=160", Some("image/png"), "image/png", (90, 160)),
            (
                "?quality=320&thumbnail_type=jpeg",
                Some("image/png"),
                "image/jpeg",
                (180, 320),
            ),
            (
                "?thumbnail_type=png",
                Some("image/jpeg"),
                "image/png",
                (225, 400),
            ),
        ] {
            let mut req = crate::test_client().get(format!("{url}{query}"));
            if let Some(accept) = accept {
                req = req.header("Accept", accept);
            }
            let mut response = req.call().unwrap();
            assert_eq!(response.headers().get("Content-Type").unwrap(), mime);
            let bytes = response.body_mut().read_to_vec().unwrap();
            let image = image::load_from_memory(&bytes).unwrap();
            assert_eq!((image.width(), image.height()), dimensions);
            let pixel = image.to_rgb8().get_pixel(20, 20).0;
            assert!(pixel[0] > 200 && pixel[1] < 60 && pixel[2] < 30);
        }
        let temporary = tempfile::tempdir().unwrap();
        let path = temporary.path().join("background.png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 220, 30, 255]))
            .save(&path)
            .unwrap();
        ws.presentations[0].slides[0].media = Some(MediaAsset {
            markers: Vec::new(),
            presentation: Default::default(),
            id: "missing".into(),
            name: "Image background".into(),
            path: path.to_string_lossy().into_owned(),
            kind: MediaKind::Image,
            looping: false,
            muted: true,
        });
        show.set_workspace(ws.clone()).unwrap();
        let bytes = crate::test_client()
            .get(format!("{url}?quality=100&thumbnail_type=png"))
            .call()
            .unwrap()
            .body_mut()
            .read_to_vec()
            .unwrap();
        let image = image::load_from_memory(&bytes).unwrap().to_rgb8();
        assert_eq!(image.get_pixel(10, 10).0, [10, 220, 30]);
        ws.presentations[0].slides[0].media.as_mut().unwrap().path =
            "/nonexistent/missing-reference.png".into();
        show.set_workspace(ws.clone()).unwrap();
        assert!(matches!(
            crate::test_client().get(&url).call(),
            Err(ureq::Error::StatusCode(422))
        ));
        ws.presentations[0].slides[0].media.as_mut().unwrap().kind = MediaKind::Video;
        show.set_workspace(ws).unwrap();
        assert!(matches!(
            crate::test_client().get(&url).call(),
            Err(ureq::Error::StatusCode(501))
        ));
        assert!(
            crate::test_client()
                .get(format!("http://{}/health", server.address))
                .call()
                .is_ok()
        );
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }

    #[test]
    fn thumbnail_query_contract_limits_and_content_negotiation() {
        let snapshot: Value =
            serde_json::from_str(include_str!("../spec/presentation-api.json")).unwrap();
        let parameters =
            snapshot["paths"]["/v1/presentation/{uuid}/thumbnail/{index}"]["get"]["parameters"]
                .as_array()
                .unwrap();
        assert_eq!(
            parameters.iter().find(|p| p["name"] == "quality").unwrap()["schema"]["default"],
            400
        );
        assert_eq!(
            thumbnail_options("", None).unwrap(),
            (400, image::ImageFormat::Jpeg)
        );
        assert_eq!(
            thumbnail_options("quality=2048&thumbnail_type=png", Some("text/html")).unwrap(),
            (2048, image::ImageFormat::Png)
        );
        assert_eq!(
            negotiate_image(Some("image/jpeg;q=0.2,image/png;q=0.8")).unwrap(),
            image::ImageFormat::Png
        );
        assert_eq!(
            negotiate_image(Some("image/png;q=0,*/*;q=1")).unwrap(),
            image::ImageFormat::Jpeg
        );
        for query in [
            "quality=0",
            "quality=2049",
            "quality=-1",
            "quality=abc",
            "quality=1&quality=2",
            "thumbnail_type=gif",
            "thumbnail_type=png&thumbnail_type=jpeg",
        ] {
            assert!(thumbnail_options(query, None).is_err(), "{query}");
        }
        assert_eq!(
            thumbnail_options("", Some("application/json")).unwrap().1,
            image::ImageFormat::Jpeg
        );
        assert!(thumbnail_options("", Some("image/png;q=0,image/jpeg;q=0")).is_err());
    }

    #[test]
    fn saturated_thumbnail_queue_does_not_block_commands_or_read_state() {
        let mut show = SharedShow::new(None).unwrap();
        show.set_workspace(workspace()).unwrap();
        let (sender, _receiver) = sync_channel(0);
        show.thumbnails = Arc::new(ThumbnailService { sender });
        let server = start_server(show.clone(), 0).unwrap();
        let url = format!("http://{}", server.address);
        let result = crate::test_client()
            .get(format!(
                "{url}/v1/presentation/test-presentation/thumbnail/0"
            ))
            .call();
        assert!(matches!(result, Err(ureq::Error::StatusCode(503))));
        crate::test_client()
            .get(format!("{url}/v1/presentation/test-presentation/0/trigger"))
            .call()
            .unwrap();
        assert_eq!(get(&format!("{url}/state"))["current"]["id"], "first-slide");
        show.shutdown.store(true, Ordering::Relaxed);
        server.thread.join().unwrap();
    }
}

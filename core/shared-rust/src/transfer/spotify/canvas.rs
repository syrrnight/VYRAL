use super::*;

const SEARCH_HASH: &str = "bc1ca2fcd0ba1013a0fc88e6cc4f190af501851e3dafd3e1ef85840297694428";
const CANVAS_HASH: &str = "575138ab27cd5c1b3e54da54d0a7cc8d85485402de26340c2145f0f6bb5e7a9f";

impl Client {
    pub async fn canvas(&self, title: &str, artist: &str, album: Option<&str>) -> Option<String> {
        let query = [Some(title), Some(artist), album]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");
        let variables = json!({"searchTerm": query,
            "offset":0,"limit":10,"numberOfTopResults":5,"includeAudiobooks":false,"includePreReleases":false});
        let mut uri = self
            .canvas_query("searchTracks", variables, SEARCH_HASH)
            .await
            .and_then(|v| search_hit(&v, title, artist, album));
        if uri.is_none() {
            let response = self
                .http
                .get("https://api.spotify.com/v1/search")
                .query(&[("q", query.as_str()), ("type", "track"), ("limit", "10")])
                .bearer_auth(&self.access_token)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?;
            uri = search_hit(&response.json().await.ok()?, title, artist, album);
        }
        let uri = uri?;
        if let Some(url) = self
            .canvas_query("canvas", json!({"trackUri":uri}), CANVAS_HASH)
            .await
            .and_then(|v| canvas_url(&v))
        {
            return Some(url);
        }
        let track = [&[10, uri.len() as u8][..], uri.as_bytes()].concat();
        let body = [&[10, track.len() as u8][..], &track].concat();
        let mut response = self
            .http
            .post("https://spclient.wg.spotify.com/canvaz-cache/v0/canvases")
            .bearer_auth(&self.access_token)
            .header("Client-Token", &self.client_token)
            .header("Content-Type", "application/protobuf")
            .header("Accept", "application/protobuf")
            .header("User-Agent", "Spotify/9.0.34.593 iOS/18.4 (iPhone15,3)")
            .body(body)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 512 * 1024 {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        protobuf_url(&bytes, &uri)
    }

    async fn canvas_query(
        &self,
        operation: &str,
        variables: Value,
        fallback_hash: &str,
    ) -> Option<Value> {
        let hash = self
            .hashes
            .ops
            .get(operation)
            .map(String::as_str)
            .unwrap_or(fallback_hash);
        self.http.post("https://api-partner.spotify.com/pathfinder/v2/query")
            .bearer_auth(&self.access_token).header("Client-Token", &self.client_token)
            .header("Spotify-App-Version", &self.client_version).header("App-platform", "WebPlayer")
            .json(&json!({"operationName":operation,"variables":variables,"extensions":{"persistedQuery":{"version":1,"sha256Hash":hash}}}))
            .send().await.ok()?.error_for_status().ok()?.json().await.ok()
    }
}

fn search_hit(data: &Value, title: &str, artist: &str, album: Option<&str>) -> Option<String> {
    let items = data
        .pointer("/data/searchV2/tracksV2/items")
        .or_else(|| data.pointer("/tracks/items"))?
        .as_array()?;
    items.iter().find_map(|item| {
        let track = item.pointer("/item/data").unwrap_or(item);
        if crate::apple::norm(track["name"].as_str()?) != crate::apple::norm(title) {
            return None;
        }
        let artists = track
            .pointer("/artists/items")
            .or_else(|| track.get("artists"))?
            .as_array()?;
        let names: Vec<_> = artists
            .iter()
            .filter_map(|a| {
                a.pointer("/profile/name")
                    .or_else(|| a.get("name"))?
                    .as_str()
            })
            .collect();
        if !crate::apple::artists_match(artist, &names.join(", ")) {
            return None;
        }
        let got_album = track
            .pointer("/albumOfTrack/name")
            .or_else(|| track.pointer("/album/name"))
            .and_then(Value::as_str);
        if let (Some(want), Some(got)) = (album.filter(|s| !s.is_empty()), got_album)
            && crate::apple::norm(want) != crate::apple::norm(got)
        {
            return None;
        }
        let uri = track["uri"].as_str()?;
        let id = uri.strip_prefix("spotify:track:")?;
        (id.len() == 22 && id.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| uri.to_owned())
    })
}

fn playable_url(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    (parsed.scheme() == "https"
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none()
        && parsed.path().to_ascii_lowercase().ends_with(".mp4"))
    .then(|| url.to_owned())
}

fn canvas_url(data: &Value) -> Option<String> {
    playable_url(data.pointer("/data/trackUnion/canvas/url")?.as_str()?)
}

fn protobuf_url(data: &[u8], uri: &str) -> Option<String> {
    fn varint(data: &mut &[u8]) -> Option<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = data.split_first()?;
            *data = rest;
            if shift == 63 && byte > 1 {
                return None;
            }
            value |= ((byte & 127) as u64) << shift;
            if byte & 128 == 0 {
                return Some(value);
            }
        }
        None
    }
    fn fields(mut data: &[u8]) -> Option<Vec<(u64, &[u8])>> {
        let mut fields = Vec::new();
        while !data.is_empty() {
            let tag = varint(&mut data)?;
            let len = match tag & 7 {
                0 => {
                    varint(&mut data)?;
                    continue;
                }
                1 => 8,
                2 => usize::try_from(varint(&mut data)?).ok()?,
                5 => 4,
                _ => return None,
            };
            if len > data.len() {
                return None;
            }
            let (value, rest) = data.split_at(len);
            if tag & 7 == 2 {
                fields.push((tag >> 3, value));
            }
            data = rest;
        }
        Some(fields)
    }
    fields(data)?
        .into_iter()
        .filter(|(tag, _)| *tag == 1)
        .find_map(|(_, item)| {
            let fields = fields(item)?;
            let text = |tag| {
                fields
                    .iter()
                    .find(|(number, _)| *number == tag)
                    .and_then(|(_, bytes)| std::str::from_utf8(bytes).ok())
            };
            (text(5)? == uri).then(|| playable_url(text(2)?)).flatten()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_search_rejects_another_recording_or_artist() {
        let response = json!({"tracks":{"items":[
            {"uri":"spotify:track:wrong", "name":"Song (Live)","artists":[{"name":"Artist"}]},
            {"uri":"spotify:track:wrong2", "name":"Song","artists":[{"name":"Someone else"}]},
            {"uri":"spotify:track:0123456789ABCDEFGHIJKL", "name":"Song","artists":[{"name":"Artist"}],"album":{"name":"Album"}}
        ]}});
        assert_eq!(
            search_hit(&response, "Song", "Artist", Some("Album")).as_deref(),
            Some("spotify:track:0123456789ABCDEFGHIJKL")
        );
        assert!(search_hit(&response, "Song", "Artist", Some("Different album")).is_none());
    }

    #[test]
    fn pathfinder_canvas_accepts_only_playable_https_video() {
        assert_eq!(canvas_url(&json!({"data":{"trackUnion":{"canvas":{"url":"https://canvaz.scdn.co/song.cnvs.mp4?x=1"}}}})).as_deref(), Some("https://canvaz.scdn.co/song.cnvs.mp4?x=1"));
        for url in [
            "file:///a.mp4",
            "https://host/image.jpg",
            "https://user:pass@host/video.mp4",
        ] {
            assert!(canvas_url(&json!({"data":{"trackUnion":{"canvas":{"url":url}}}})).is_none());
        }
    }

    #[test]
    fn protobuf_fallback_selects_the_requested_tracks_clip() {
        let field = |tag, value: &[u8]| {
            let mut bytes = vec![tag, value.len() as u8];
            bytes.extend(value);
            bytes
        };
        let item = |uri: &str, url: &str| {
            field(
                10,
                &[field(18, url.as_bytes()), field(42, uri.as_bytes())].concat(),
            )
        };
        let response = [
            item("spotify:track:other", "https://host/other.mp4"),
            item("spotify:track:wanted", "https://host/wanted.mp4"),
        ]
        .concat();
        assert_eq!(
            protobuf_url(&response, "spotify:track:wanted").as_deref(),
            Some("https://host/wanted.mp4")
        );
        assert!(protobuf_url(&response, "spotify:track:missing").is_none());
        assert!(protobuf_url(&[10, 255], "spotify:track:wanted").is_none());
    }
}

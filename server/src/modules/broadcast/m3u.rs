//! Pembaca file M3U. Hanya membaca teks; `tvg-logo` diabaikan karena server
//! tidak pernah mengambil alamat dari isi file.

use crate::modules::broadcast::model::{Protocol, clean_stream_url};

#[derive(Debug, PartialEq)]
pub struct Entry {
    pub line: usize,
    pub name: String,
    pub group: Option<String>,
    pub number: Option<u32>,
    pub url: String,
    pub protocol: Protocol,
}

#[derive(Debug, PartialEq)]
pub struct Skipped {
    pub line: usize,
    pub reason: &'static str,
}

fn attribute(info: &str, key: &str) -> Option<String> {
    let marker = format!("{key}=\"");
    let start = info.find(&marker)? + marker.len();
    let length = info[start..].find('"')?;
    let value = info[start..start + length].trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Koma pertama di luar tanda kutip memisahkan atribut dan nama kanal.
fn split_info(info: &str) -> Option<(&str, &str)> {
    let mut quoted = false;
    for (index, c) in info.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => return Some((&info[..index], &info[index + 1..])),
            _ => {}
        }
    }
    None
}

pub fn parse(content: &str) -> (Vec<Entry>, Vec<Skipped>) {
    let (mut entries, mut skipped) = (Vec::new(), Vec::new());
    let mut pending: Option<(usize, String)> = None;

    for (index, raw) in content.trim_start_matches('\u{feff}').lines().enumerate() {
        let (line, text) = (index + 1, raw.trim());
        if let Some(info) = text.strip_prefix("#EXTINF:") {
            if let Some((previous, _)) = pending.replace((line, info.to_owned())) {
                skipped.push(Skipped {
                    line: previous,
                    reason: "tidak ada alamat siaran",
                });
            }
            continue;
        }
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let Some((info_line, info)) = pending.take() else {
            skipped.push(Skipped {
                line,
                reason: "alamat tanpa baris #EXTINF",
            });
            continue;
        };
        let Some((attributes, name)) = split_info(&info).filter(|(_, n)| !n.trim().is_empty())
        else {
            skipped.push(Skipped {
                line: info_line,
                reason: "nama kanal kosong",
            });
            continue;
        };
        let Some(protocol) = Protocol::guess(text) else {
            skipped.push(Skipped {
                line,
                reason: "jenis alamat tidak didukung (hanya udp, http, https)",
            });
            continue;
        };
        let Ok(url) = clean_stream_url(protocol, text) else {
            skipped.push(Skipped {
                line,
                reason: "alamat tidak valid",
            });
            continue;
        };
        entries.push(Entry {
            line: info_line,
            name: name.trim().chars().take(120).collect(),
            group: attribute(attributes, "group-title").map(|g| g.chars().take(60).collect()),
            number: attribute(attributes, "tvg-chno")
                .and_then(|n| n.parse().ok())
                .filter(|n| (1..=9999).contains(n)),
            url,
            protocol,
        });
    }
    if let Some((line, _)) = pending {
        skipped.push(Skipped {
            line,
            reason: "tidak ada alamat siaran",
        });
    }
    (entries, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_attributes_and_reports_unusable_lines() {
        let file = "\u{feff}#EXTM3U\r\n\
            #EXTINF:-1 tvg-chno=\"7\" group-title=\"Berita, Olahraga\" tvg-logo=\"http://x\",Kanal Satu\r\n\
            udp://@239.0.0.1:1234\r\n\
            #EXTINF:-1,Kanal Dua\r\n\
            https://tv.test/live.m3u8?token=a\r\n\
            #EXTINF:-1,Tidak Didukung\r\n\
            rtsp://tv.test/1\r\n\
            #EXTINF:-1,Tanpa Alamat\r\n";
        let (entries, skipped) = parse(file);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].name, "Kanal Satu");
        assert_eq!(entries[0].number, Some(7));
        assert_eq!(entries[0].group.as_deref(), Some("Berita, Olahraga"));
        assert_eq!(entries[1].protocol, Protocol::Hls);
        assert_eq!(skipped.iter().map(|s| s.line).collect::<Vec<_>>(), [7, 8]);
    }
}

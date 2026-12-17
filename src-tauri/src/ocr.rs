//! Reads the text in a picture with the reader built into Windows (`Windows.Media.Ocr`).

use serde::Serialize;
use translator_core::picture::Paragraph;

/// Paragraphs in reading order, with rects in the pixels of the picture that was read.
#[derive(Debug, Serialize)]
pub struct ReadResult {
    pub paragraphs: Vec<Paragraph>,
    /// The text's angle in degrees, 0 when Windows reports none.
    pub angle: f64,
    /// No Chinese (Simplified) reader is installed, so Chinese text could not be read.
    pub chinese_missing: bool,
}

/// Reads a PNG. Blocks while Windows reads: call it off the async runtime's threads.
#[cfg(windows)]
pub fn read(png: &[u8]) -> Result<ReadResult, String> {
    windows_ocr::read(png)
}

#[cfg(not(windows))]
pub fn read(_png: &[u8]) -> Result<ReadResult, String> {
    Err(translator_core::i18n::Msg::OcrNeedsWindows.text().into())
}

/// Indexes of the first English tag and the first Chinese (Simplified) tag.
#[cfg(any(windows, test))]
fn pick_languages<S: AsRef<str>>(tags: &[S]) -> (Option<usize>, Option<usize>) {
    let en = tags.iter().position(|t| t.as_ref().starts_with("en"));
    let zh = tags.iter().position(|t| {
        let t = t.as_ref();
        t.starts_with("zh-Hans") || t.starts_with("zh-CN")
    });
    (en, zh)
}

#[cfg(windows)]
mod windows_ocr {
    use translator_core::i18n::Msg;
    use translator_core::picture::{group_paragraphs, merge_passes, OcrLine, OcrWord, Rect};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::{OcrEngine, OcrResult};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    use super::{pick_languages, ReadResult};

    pub fn read(png: &[u8]) -> Result<ReadResult, String> {
        let p = read_passes(png)?;
        let merged = merge_passes(p.english, p.chinese);
        Ok(ReadResult { paragraphs: group_paragraphs(&merged), angle: p.angle, chinese_missing: p.chinese_missing })
    }

    /// What each reader saw, before the passes are merged.
    pub struct Passes {
        pub english: Option<Vec<OcrLine>>,
        pub chinese: Option<Vec<OcrLine>>,
        pub angle: f64,
        pub chinese_missing: bool,
    }

    /// Each pass's text angle (English, Chinese), for the diagnostic.
    #[cfg(test)]
    pub fn pass_angles(png: &[u8]) -> Result<(Option<f64>, Option<f64>), String> {
        let bitmap = decode(png).map_err(failed)?;
        let langs: Vec<Language> = OcrEngine::AvailableRecognizerLanguages().map_err(failed)?.into_iter().collect();
        let tags: Vec<String> = langs.iter().map(|l| l.LanguageTag().map(|t| t.to_string()).unwrap_or_default()).collect();
        let (en, zh) = pick_languages(&tags);
        let angle = |i: Option<usize>| -> Result<Option<f64>, String> {
            let Some(i) = i else { return Ok(None) };
            let result = recognize(&langs[i], &bitmap).map_err(failed)?;
            Ok(result.TextAngle().ok().and_then(|a| a.Value().ok()))
        };
        Ok((angle(en)?, angle(zh)?))
    }

    /// The tags of the installed readers.
    #[cfg(test)]
    pub fn reader_tags() -> Result<Vec<String>, String> {
        let langs = OcrEngine::AvailableRecognizerLanguages().map_err(failed)?;
        Ok(langs.into_iter().map(|l| l.LanguageTag().map(|t| t.to_string()).unwrap_or_default()).collect())
    }

    pub fn read_passes(png: &[u8]) -> Result<Passes, String> {
        let bitmap = decode(png).map_err(|_| Msg::NotAPicture.text().to_string())?;
        let langs: Vec<Language> = OcrEngine::AvailableRecognizerLanguages().map_err(failed)?.into_iter().collect();
        let tags: Vec<String> = langs
            .iter()
            .map(|l| l.LanguageTag().map(|t| t.to_string()).unwrap_or_default())
            .collect();
        let (en, zh) = pick_languages(&tags);
        let english = match en {
            Some(i) => Some(recognize(&langs[i], &bitmap).map_err(failed)?),
            // No English reader: the one for the user's own languages reads the text instead.
            None => match OcrEngine::TryCreateFromUserProfileLanguages() {
                Ok(engine) => Some(engine.RecognizeAsync(&bitmap).and_then(|op| op.join()).map_err(failed)?),
                Err(_) => None,
            },
        };
        let chinese = zh.map(|i| recognize(&langs[i], &bitmap)).transpose().map_err(failed)?;
        // The English pass's angle, unless only the Chinese pass ran.
        let angle = english
            .as_ref()
            .or(chinese.as_ref())
            .and_then(|r| r.TextAngle().ok())
            .and_then(|a| a.Value().ok())
            .unwrap_or(0.0);
        Ok(Passes {
            english: english.as_ref().map(lines).transpose().map_err(failed)?,
            chinese: chinese.as_ref().map(lines).transpose().map_err(failed)?,
            angle,
            chinese_missing: zh.is_none(),
        })
    }

    /// Windows errors name the failing call, never the picture or its text.
    fn failed(e: windows::core::Error) -> String {
        Msg::OcrFailed.fill(&[("error", &e.to_string())])
    }

    fn decode(png: &[u8]) -> windows::core::Result<SoftwareBitmap> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png)?;
        writer.StoreAsync()?.join()?;
        // Detached, so letting go of the writer leaves the stream open.
        writer.DetachStream()?;
        stream.Seek(0)?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
        decoder
            .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied)?
            .join()
    }

    fn recognize(lang: &Language, bitmap: &SoftwareBitmap) -> windows::core::Result<OcrResult> {
        OcrEngine::TryCreateFromLanguage(lang)?.RecognizeAsync(bitmap)?.join()
    }

    /// Each line's words with their boxes. The line's own text is not used: `group_paragraphs`
    /// joins the words (`join_words`), so Chinese is not split by spaces.
    fn lines(result: &OcrResult) -> windows::core::Result<Vec<OcrLine>> {
        let mut out = Vec::new();
        for line in result.Lines()? {
            let mut words = Vec::new();
            for word in line.Words()? {
                let b = word.BoundingRect()?;
                words.push(OcrWord {
                    text: word.Text()?.to_string(),
                    rect: Rect { x: f64::from(b.X), y: f64::from(b.Y), w: f64::from(b.Width), h: f64::from(b.Height) },
                });
            }
            out.push(OcrLine { words });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_first_english_and_simplified_chinese_readers() {
        assert_eq!(pick_languages(&["fr-FR", "en-GB", "en-US", "zh-Hans-CN", "zh-CN"]), (Some(1), Some(3)));
        assert_eq!(pick_languages(&["zh-Hant-TW", "zh-CN", "en"]), (Some(2), Some(1)));
        assert_eq!(pick_languages(&["en-US", "zh-Hant-TW", "zh-TW"]), (Some(0), None));
        assert_eq!(pick_languages::<&str>(&[]), (None, None));
    }

    #[cfg(windows)]
    #[test]
    fn bytes_windows_cannot_decode_are_not_a_picture() {
        assert_eq!(read(b"not a picture").unwrap_err(), "This file isn't a picture the app can open.");
    }

    /// The synthetic pictures in tests/fixtures/ocr (drawn by make_fixtures.py).
    #[cfg(windows)]
    fn fixture(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ocr").join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// The paragraphs Windows reads in a fixture.
    #[cfg(windows)]
    fn paragraphs(name: &str) -> Vec<String> {
        let read = read(&fixture(name)).unwrap();
        assert!(!read.chinese_missing, "the Chinese (Simplified) OCR reader is not installed");
        read.paragraphs.into_iter().map(|p| p.text).collect()
    }

    /// What Windows reads in the synthetic pictures, end to end. Needs the en-US and zh-CN OCR
    /// languages, which CI installs: `cargo test -p translator ocr_ -- --ignored`.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn ocr_reads_the_synthetic_pictures() {
        let han = |p: &String| p.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
        // Italic and upright serif English: the Chinese reader's stray ideographs stay out.
        let captions = [
            "a. Rx populated with empty buffers. Three packets arrive.",
            "b. NIC stores the incoming packets in Rx at the head, updating the head and the CR accordingly.",
            "c. CPU re-arms the Rx ring with fresh buffers and processes the packets, notifying the NIC about the updated Rx tail.",
        ];
        let figure = "Figure 1: PrivRing packet reception using a single private receive ring and associated completion ring. \
            For simplicity, we depict only the Rx ring's head and tail positions.";
        for scale in ["", "@2x"] {
            assert_eq!(paragraphs(&format!("italic_captions{scale}.png")), captions, "{scale}");
            assert_eq!(paragraphs(&format!("upright_caption{scale}.png")), [figure], "{scale}");
            let small = paragraphs(&format!("italic_captions_small{scale}.png"));
            assert_eq!(small.len(), 3, "{scale}: {small:?}");
            assert!(!small.iter().any(han), "{scale}: {small:?}");
            assert_eq!(
                paragraphs(&format!("chinese{scale}.png")),
                ["网卡把收到的数据包存入接收环的头部，并相应地更新头指针和完成环。处理器随后用新的缓冲区重新填充接收环。"],
                "{scale}"
            );
            assert_eq!(
                paragraphs(&format!("mixed{scale}.png")),
                [
                    "The receive ring holds the buffers the NIC fills with incoming packets.",
                    "打开 README 文件查看接收环的说明。",
                    "The CPU then hands fresh buffers back to the ring.",
                ],
                "{scale}"
            );
            assert_eq!(
                paragraphs(&format!("labels{scale}.png")),
                ["b. NIC stores the incoming packets in Rx at the head,", "NIC", "core", "CR", "tail", "head"],
                "{scale}"
            );
        }
        // Chinese lines with Latin words keep both: the Chinese reader's Chinese, the English
        // reader's Latin ("3.12", not "3 彐 2").
        for name in ["mixed_lines.png", "mixed_lines@2x.png"] {
            let all = paragraphs(name).join("\n").to_lowercase();
            for part in ["请阅读 readme", "安装 python 3.12", "在 src-tauri/src/ocr.rs 中修改 merge_passes 函数", "使用 windows ocr 识别 english text"] {
                assert!(all.contains(part), "{name}: {part} in {all:?}");
            }
        }
        // A tilted picture: Windows turns it straight, so its lines are not interleaved.
        for name in ["mixed_tilt3.png", "mixed_tilt3@2x.png", "mixed_tilt8.png", "mixed_tilt8@2x.png"] {
            let all = paragraphs(name).join("\n");
            for part in ["The receive ring holds the buffers the NIC fills with incoming packets.", "打开 README 文件查看接收环的说明。", "The CPU then hands fresh buffers back to the ring."] {
                assert!(all.contains(part), "{name}: {part} in {all:?}");
            }
        }
        // Windows reads neither 是/否 nor 图/表 alone; the English sentence above them is intact.
        for name in ["short_chinese.png", "short_chinese@2x.png"] {
            assert_eq!(paragraphs(name)[0], "Delete the selected file?", "{name}");
        }
        // Labels under a caption line stay out of the caption, one paragraph each. The fewest
        // labels Windows reads in each (it reads none in label_row_sub@2x).
        for (name, fewest) in [("label_row.png", 1), ("label_row@2x.png", 7), ("label_row_sub.png", 7), ("label_row_sub@2x.png", 0)] {
            let ps = paragraphs(name);
            assert_eq!(ps[0], "CR accordingly.", "{name}: {ps:?}");
            assert!(ps[1..].iter().all(|p| p.starts_with('b') && p.len() == 2), "{name}: {ps:?}");
            assert!(ps.len() > fewest, "{name}: {ps:?}");
        }
    }

    /// Prints what each reader sees in each fixture, at 1x and 2x, then the merged lines and the
    /// paragraphs. Synthetic text only. `cargo test -p translator ocr_diagnostic -- --ignored --nocapture`
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn ocr_diagnostic() {
        use translator_core::picture::{group_paragraphs, join_words, merge_passes, OcrLine};

        fn show(tag: &str, lines: &[OcrLine]) {
            for l in lines {
                let texts: Vec<&str> = l.words.iter().map(|w| w.text.as_str()).collect();
                let Some(first) = l.words.first() else { continue };
                let last = l.words.last().unwrap_or(first);
                let h = l.words.iter().map(|w| w.rect.h).fold(0.0, f64::max);
                // Gaps between neighbouring words, in line heights.
                let gaps: Vec<String> = l
                    .words
                    .windows(2)
                    .map(|p| format!("{:.2}", (p[1].rect.x - (p[0].rect.x + p[0].rect.w)) / h))
                    .collect();
                println!(
                    "  [{tag}] x={:.0} y={:.0} w={:.0} h={h:.0} | {} | gaps {}",
                    first.rect.x,
                    first.rect.y,
                    last.rect.x + last.rect.w - first.rect.x,
                    join_words(&texts),
                    gaps.join(" ")
                );
                // Each word's box: text[x,y,w,h].
                let boxes: Vec<String> = l
                    .words
                    .iter()
                    .map(|w| format!("{}[{:.0},{:.0},{:.0},{:.0}]", w.text, w.rect.x, w.rect.y, w.rect.w, w.rect.h))
                    .collect();
                println!("      words {}", boxes.join(" "));
            }
        }

        println!("readers: {:?}", windows_ocr::reader_tags().unwrap());
        let names = ["italic_captions", "italic_captions_small", "upright_caption", "chinese", "mixed", "labels", "label_row", "label_row_sub", "mixed_lines", "short_chinese", "mixed_tilt3", "mixed_tilt8"];
        for name in names {
            for scale in ["", "@2x"] {
                let file = format!("{name}{scale}.png");
                println!("=== {file}");
                let p = windows_ocr::read_passes(&fixture(&file)).unwrap();
                println!("  angle {} chinese_missing {}", p.angle, p.chinese_missing);
                println!("  angles (en, zh) {:?}", windows_ocr::pass_angles(&fixture(&file)).unwrap());
                show("en", p.english.as_deref().unwrap_or_default());
                show("zh", p.chinese.as_deref().unwrap_or_default());
                let merged = merge_passes(p.english, p.chinese);
                show("merged", &merged);
                for para in group_paragraphs(&merged) {
                    println!("  [para] {}", para.text);
                }
            }
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn other_systems_cannot_read_pictures() {
        assert_eq!(read(b"png").unwrap_err(), "Reading pictures needs Windows");
    }
}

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
    Err("Reading pictures needs Windows".into())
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
    use translator_core::picture::{group_paragraphs, merge_passes, OcrLine, OcrWord, Rect};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::{OcrEngine, OcrResult};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    use super::{pick_languages, ReadResult};

    pub fn read(png: &[u8]) -> Result<ReadResult, String> {
        let bitmap = decode(png).map_err(|_| "This file isn't a picture the app can open.".to_string())?;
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
        let english_lines = english.as_ref().map(lines).transpose().map_err(failed)?;
        let chinese_lines = chinese.as_ref().map(lines).transpose().map_err(failed)?;
        let merged = merge_passes(english_lines, chinese_lines);
        // The English pass's angle, unless only the Chinese pass ran.
        let angle = english
            .as_ref()
            .or(chinese.as_ref())
            .and_then(|r| r.TextAngle().ok())
            .and_then(|a| a.Value().ok())
            .unwrap_or(0.0);
        Ok(ReadResult { paragraphs: group_paragraphs(&merged), angle, chinese_missing: zh.is_none() })
    }

    /// Windows errors name the failing call, never the picture or its text.
    fn failed(e: windows::core::Error) -> String {
        format!("Windows couldn't read this picture: {e}")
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

    #[cfg(not(windows))]
    #[test]
    fn other_systems_cannot_read_pictures() {
        assert_eq!(read(b"png").unwrap_err(), "Reading pictures needs Windows");
    }
}

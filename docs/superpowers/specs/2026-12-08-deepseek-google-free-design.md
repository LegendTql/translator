# DeepSeek engine and free Google Translate (Zotero-style) — short design

Date: 2026-12-08. Status: approved by user 2026-12-08 (playback confirmed: "yes, I check it, now you can implement it").
Extends: `2026-12-08-translator-design.md` (rev 2).

## Intent
- The user translates with DeepSeek's API and wants it as a first-class engine, not a hand-configured OpenAI-compatible profile.
- The user wants Google Translate the way Zotero's translate plugin does it: no API key, using Google's free web endpoint. **The user accepts** that this endpoint is unofficial: Google may rate-limit or block it, and it is against Google's terms. This replaces the rev-2 anti-goal "official APIs only" for this one engine.

## Goals
1. **DeepSeek engine** (id `deepseek`, name "DeepSeek"):
   - Key only; base URL `https://api.deepseek.com/v1` is fixed. Model is configurable, default `deepseek-chat` (new setting `deepseek_model`).
   - Same behaviour as the other LLM engines: streaming, code-block protection, Markdown preserved.
   - Implemented by reusing `OpenAiEngine`.
2. **Free Google engine** (id `google-free`, name "Google Translate (free)"):
   - No key.
   - Default engine for new installs.
   - Existing "Google" (Cloud, keyed) is renamed "Google Cloud" and kept.
3. Markdown, detection, rules and copy work as before for both engines.
4. When the free endpoint is blocked or rate-limited (HTTP 429/403, or a non-JSON response such as the "Sorry…" captcha page), the user sees: "Google Translate (free) is unavailable right now — try again later or switch engine (Ctrl+E)".

## Non-goals
- Token or "tk" signing, mirrors, or proxies.
- Retry storms. At most 1 retry, after a short delay, and only on 429.

## Approaches (Markdown with a plain-text endpoint)
| Approach | Trade-off |
|---|---|
| **A. Reuse the per-block HTML segment pipeline via `SegmentTranslator`** if the free endpoint accepts HTML (Chrome's `translate_a/t?client=gtx&format=html` form). *Chosen if a live probe shows tags and `translate="no"` survive.* | Same guarantees as Google Cloud/DeepL. Depends on the endpoint accepting HTML. |
| **B. Plain text per segment with numbered placeholders** for keeps, e.g. `⟦0⟧`, mapped back afterwards. *Fallback.* | Works with the `translate_a/single?client=gtx&dt=t` form that Zotero uses. Inline formatting (bold, links) is kept only as opaque placeholders, so the emphasis markers stay where they were in the source. |

**Chosen: B.** A live probe from the dev server returned Google's "Sorry…" block page for both endpoint forms, because data-centre IPs are blocked, so A could not be verified. B uses exactly the request form Zotero uses and doesn't depend on anything that couldn't be checked. The "Sorry" HTML page must be detected and mapped to the block message in goal 4. Tests use mocked responses; the user's PC is the live check.

## Decided by the user
- DeepSeek as its own engine.
- Free keyless Google like Zotero, with the risk accepted.

## Claude's calls
- Engine ids and names.
- Free Google is the default for new installs.
- Google Cloud is kept and renamed.
- `deepseek_model` setting.
- Wording of the block message.
- One retry on 429.
- Settings migration: existing settings files gain `deepseek_model` via `#[serde(default)]`; `version` stays 1.

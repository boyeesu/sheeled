//! Sentence carriers for generated values.
//!
//! A bare number is not useful training data; a *sentence around it* is. These
//! templates place a value in realistic context — English, Nigerian Pidgin,
//! Swahili and Hausa — so the model learns the surrounding language as well as
//! the token.
//!
//! `{}` is the placeholder for the entity value.

use crate::rng::Rng;

/// A carrier template, tagged with the language it is written in.
#[derive(Clone, Copy, Debug)]
pub struct Template {
    pub lang: &'static str,
    /// Format string with exactly one `{}`.
    pub body: &'static str,
}

/// Positive carriers: the value is genuinely an entity of its kind.
pub const POSITIVE: &[Template] = &[
    // English (neutral)
    Template {
        lang: "en",
        body: "The customer's {v} is {x}.",
    },
    Template {
        lang: "en",
        body: "Please update the record with {x} for the {v}.",
    },
    Template {
        lang: "en",
        body: "We hold {x} on file as the {v}.",
    },
    Template {
        lang: "en",
        body: "Verify the {v}: {x}.",
    },
    Template {
        lang: "en",
        body: "Details — {v}: {x} — received.",
    },
    Template {
        lang: "en",
        body: "Kindly confirm the {x} is the correct {v}.",
    },
    // Nigerian Pidgin
    Template {
        lang: "pcm",
        body: "Oga, we don put {x} for your {v}.",
    },
    Template {
        lang: "pcm",
        body: "Send your {v} {x} make we check am.",
    },
    Template {
        lang: "pcm",
        body: "Na {x} be my {v}, abeg.",
    },
    // Swahili
    Template {
        lang: "sw",
        body: "Namba yako ya {v} ni {x}.",
    },
    Template {
        lang: "sw",
        body: "Tafadhali thibitisha {v} {x}.",
    },
    Template {
        lang: "sw",
        body: "Tumepokea {v} yako: {x}.",
    },
    // Hausa
    Template {
        lang: "ha",
        body: "Lambar {v} naka ita ce {x}.",
    },
    Template {
        lang: "ha",
        body: "Don Allah tabbatar da {v} {x}.",
    },
    Template {
        lang: "ha",
        body: "Mun sami {v} {x}.",
    },
];

/// Carriers with **two** entity slots (`{v1}`/`{x1}` and `{v2}`/`{x2}`).
///
/// Real prompts mention more than one identifier ("customer NIN ... and phone
/// ..."). Training only on single-entity sentences teaches a model to expect
/// exactly one span and mislabel the rest — a failure that shows up the moment
/// a two-entity prompt appears.
pub const PAIRS: &[&str] = &[
    "Customer {v1} {x1} and {v2} {x2} on file.",
    "Update the record: {v1} is {x1}, {v2} is {x2}.",
    "We hold {x1} as the {v1} and {x2} as the {v2}.",
    "Verify {v1} {x1} and {v2} {x2} before proceeding.",
    "Oga, {v1} na {x1} and {v2} na {x2}.",
    "Namba ya {v1} ni {x1}, ya {v2} ni {x2}.",
];

/// Render a two-entity carrier.
///
/// Returns `(sentence, language, placed1, placed2)`; values are placed
/// verbatim (no regrouping) so the caller can annotate them directly.
pub fn render_pair(
    rng: &mut Rng,
    noun1: &str,
    value1: &str,
    noun2: &str,
    value2: &str,
) -> (String, &'static str) {
    let body = rng.pick(PAIRS);
    let text = body
        .replace("{v1}", noun1)
        .replace("{x1}", value1)
        .replace("{v2}", noun2)
        .replace("{x2}", value2);
    // The pair carriers are deliberately mixed-language; report English as the
    // conservative default for provenance.
    (text, "en")
}

/// Human-readable names for entities, used in templates via `{v}`.
///
/// These are the *words people actually say*, which is what an anchor keyword
/// is; they are not the machine labels.
pub fn noun(entity: sheeled_core::EntityKind) -> &'static str {
    use sheeled_core::EntityKind::*;
    match entity {
        NgNin => "NIN",
        NgBvn => "BVN",
        NgTinNrs | NgTinJtb | NgTaxId2026 => "TIN",
        NgNuban => "account number",
        NgPhone => "phone number",
        NgVerveCard | NgAfriGoCard | PaymentCard => "card number",
        KeNationalId => "ID number",
        KeKraPin => "KRA PIN",
        KePhone => "phone number",
        KeMpesaPaybill => "paybill",
        KeMpesaTill => "till number",
        SaIdNumber => "ID number",
        SaTaxRef => "tax reference",
        SaPhone => "phone number",
        SaPassport => "passport number",
        GhCardPin => "Ghana Card PIN",
        GhGraTin => "TIN",
        GhPhone => "phone number",
        EgNationalId => "national ID",
        EgPhone => "phone number",
        EgMeezaCard => "Meeza card",
        RwNationalId => "national ID",
        RwPhone => "phone number",
        MaCin => "CIN",
        MaPhone => "phone number",
        SnNin => "NIN",
        SnPhone => "phone number",
        EtFayda => "Fayda number",
        EtPhone => "phone number",
        TzNida => "NIDA number",
        TzPhone => "phone number",
        UgNin => "NIN",
        UgPhone => "phone number",
        PhoneNumber => "phone number",
        EmailAddress => "email address",
        Person => "name",
        Address => "address",
        // Non-exhaustive upstream: a new variant without a noun here degrades
        // to a neutral word rather than failing the build.
        _ => "reference",
    }
}

/// Render a positive carrier for `value` with noun `noun`.
///
/// Returns `(sentence, language, placed_value)`. The placed value may differ
/// from the input — digits are sometimes grouped — so the caller must annotate
/// the *placed* value, not the original.
pub fn render_positive(rng: &mut Rng, noun: &str, value: &str) -> (String, &'static str, String) {
    render_positive_opts(rng, noun, value, false)
}

/// Like [`render_positive`], but with control over digit grouping.
///
/// Grouping (`0803 123 4567`) is useful for *training* a model to see spaced
/// identifiers, but it makes the value undetectable by the rules engine. The
/// regression corpus therefore renders ungrouped, so its positives stay
/// rule-detectable; the training set groups some, on purpose.
pub fn render_positive_opts(
    rng: &mut Rng,
    noun: &str,
    value: &str,
    group: bool,
) -> (String, &'static str, String) {
    let t = rng.pick(POSITIVE);
    let value = if group && value.chars().all(|c| c.is_ascii_digit()) && rng.chance(1, 4) {
        group_digits(value, rng)
    } else {
        value.to_string()
    };
    (
        t.body.replace("{v}", noun).replace("{x}", &value),
        t.lang,
        value,
    )
}

/// Insert spaces or hyphens into a digit run, grouping in 3s or 4s.
fn group_digits(value: &str, rng: &mut Rng) -> String {
    let group = if rng.chance(1, 2) { 3 } else { 4 };
    let digits: Vec<char> = value.chars().collect();
    let mut out = String::new();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && i % group == 0 {
            out.push(if rng.chance(1, 2) { ' ' } else { '-' });
        }
        out.push(*c);
    }
    out
}

/// Positive carriers for **person names**, mostly without a keyword, so the
/// model does not learn "a name only appears after the word *name*".
pub const PERSON_CARRIERS: &[&str] = &[
    "The applicant {x} submitted the form yesterday.",
    "My name na {x}, I dey stay for Ibadan.",
    "Kindly contact {x} about the application.",
    "I travelled to Kano with {x} last week.",
    "{x} is the officer handling the case.",
    "Forward the documents to {x} in Nairobi.",
    "Her neighbour {x} confirmed the address.",
    "Please call {x} back before close of business.",
];

/// Positive carriers for **postal addresses**.
pub const ADDRESS_CARRIERS: &[&str] = &[
    "I live at {x}.",
    "Deliver the parcel to {x}.",
    "Her residence is {x}.",
    "Send it to {x} before Friday.",
    "The office is at {x}.",
    "Our registered address is {x}.",
];

/// Render a positive sentence for an unstructured entity (`PERSON`, `ADDRESS`),
/// which has a keyword-free carrier rather than a `{v}: {x}` field shape.
pub fn render_unstructured(
    rng: &mut Rng,
    value: &str,
    carriers: &[&str],
) -> (String, &'static str, String) {
    let body = rng.pick(carriers);
    (body.replace("{x}", value), "en", value.to_string())
}

/// Render a positive carrier appropriate to the entity's *shape*.
///
/// Structured identifiers use the `{v}: {x}` field carriers (there is a word
/// people actually say, and the model should learn it). Unstructured personal
/// data — a name, a postal address — has no such keyword, so it uses the
/// keyword-free carriers from [`PERSON_CARRIERS`]/[`ADDRESS_CARRIERS`].
pub fn render_for_entity(
    rng: &mut Rng,
    entity: sheeled_core::EntityKind,
    value: &str,
    group: bool,
) -> (String, &'static str, String) {
    match entity {
        sheeled_core::EntityKind::Person => render_unstructured(rng, value, PERSON_CARRIERS),
        sheeled_core::EntityKind::Address => render_unstructured(rng, value, ADDRESS_CARRIERS),
        _ => render_positive_opts(rng, noun(entity), value, group),
    }
}

/// Negative carriers of the "bare value" kind: a value that *looks* like an
/// entity but has no anchoring context.
///
/// These are the hard negatives the resolver already suppresses, and a model
/// trained without them learns to fire on any matching digit run.
pub const NEGATIVE: &[&str] = &[
    "Order reference {x} shipped today.",
    "The meeting is scheduled for ticket {x}.",
    "Batch {x} completed successfully.",
    "Transaction {x} was reversed by the bank.",
    "Reference number {x} not found.",
    "Shipment {x} left the warehouse.",
    "Invoice line {x} needs review.",
    "Sequence {x} is out of range.",
];

/// Negative carriers that name an **anchor keyword but supply no value**.
///
/// A model that only ever sees a keyword next to a real value learns "keyword
/// implies entity" and fires on any nearby number. These teach the opposite:
/// the word "account" alone is not an account number.
pub const NEGATIVE_KEYWORD_ONLY: &[&str] = &[
    "Please update the account details when you get a chance.",
    "The BVN on file does not match our records.",
    "Kindly resend the NIN once the system is back.",
    "Her bank account was flagged for review.",
    "We could not verify the card details supplied.",
    "The KRA PIN section was left blank.",
    "Confirm the phone number before we proceed.",
    "TIN registration is still pending with the tax office.",
];

/// Negative carriers with **short or formatted numbers** that are not PII.
///
/// A five-digit branch code, a spaced amount, a year — all shapes the model
/// over-fired on.
pub const NEGATIVE_INNOCUOUS_NUMBERS: &[&str] = &[
    "Branch code 12345 serves the northern region.",
    "The building has 24 floors and 360 units.",
    "Meeting at 09:00 in room 402.",
    "Order 8421 and 7702 were both cancelled.",
    "The fare rose from 250 to 300 naira.",
    "Insert card and enter your 4-digit ATM PIN.",
];

/// Render a negative carrier for a digit-looking `value`.
///
/// Negative carriers are English only for now; the `&'static str` keeps the
/// return shape parallel with [`render_positive`].
///
/// There is deliberately no "name" family here any more: since Sheeled detects
/// `PERSON`, a sentence containing a name is a *positive* (see
/// [`PERSON_CARRIERS`]), not a negative. A negative must contain no entity at
/// all.
pub fn render_negative(rng: &mut Rng, value: &str) -> (String, &'static str) {
    // Mix the families so a model sees every kind of "not an entity": a bare
    // value, a keyword with no value, and an innocuous number.
    match rng.below(8) {
        0 | 1 => (rng.pick(NEGATIVE_KEYWORD_ONLY).to_string(), "en"),
        2 | 3 => (rng.pick(NEGATIVE_INNOCUOUS_NUMBERS).to_string(), "en"),
        _ => (rng.pick(NEGATIVE).replace("{x}", value), "en"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_has_both_placeholders() {
        for t in POSITIVE {
            assert!(t.body.contains("{v}"), "missing {{v}} in {}", t.body);
            assert!(t.body.contains("{x}"), "missing {{x}} in {}", t.body);
        }
    }

    #[test]
    fn negation_carriers_have_the_slot() {
        for t in NEGATIVE {
            assert!(t.contains("{x}"));
        }
    }

    #[test]
    fn rendering_substitutes_everything() {
        let mut rng = Rng::new(1);
        let (out, _lang, _placed) = render_positive(&mut rng, "NIN", "13478900989");
        assert!(out.contains("13478900989"));
        assert!(!out.contains("{v}"));
        assert!(!out.contains("{x}"));
    }

    #[test]
    fn negative_rendering_substitutes() {
        // Negatives come in several families; when a value slot is used the
        // value must appear, and no template may leave a placeholder behind.
        let mut rng = Rng::new(1);
        for _ in 0..200 {
            let (out, _lang) = render_negative(&mut rng, "13478900989");
            assert!(!out.contains("{x}"), "unfilled placeholder: {out}");
            assert!(!out.contains("{v}"), "unfilled placeholder: {out}");
        }
    }

    #[test]
    fn nouns_are_not_empty() {
        for e in sheeled_core::all_entity_kinds() {
            assert!(!noun(e).is_empty(), "{e:?} has no noun");
        }
    }
}

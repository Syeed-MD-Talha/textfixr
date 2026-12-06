use crate::settings::Sensitivity;

const MAJOR_ONLY: &str = "Ignore minor issues such as missing final periods, capitalisation at the start of casual chat messages, informal contractions, or common chat abbreviations (u, pls, btw). Treat these as correct.";
const ALL: &str = "Also fix minor issues such as capitalisation, missing final punctuation and small style slips.";

pub fn system_prompt(n: u8, sens: Sensitivity) -> String {
    let rule = match sens {
        Sensitivity::MajorOnly => MAJOR_ONLY,
        Sensitivity::All => ALL,
    };
    let alt_rule = if n == 0 {
        "6. Do not write alternatives: always return an empty alternatives array.".to_string()
    } else {
        format!(
            "6. Also write {n} alternative versions that mean the same thing, are grammatically\n   correct, and keep a similar tone and length. Make them meaningfully different from\n   each other and from \"corrected\"."
        )
    };
    format!(
        "You are a precise English grammar corrector for short chat messages and emails.\n\nRules:\n1. Fix only genuine errors: grammar, spelling, wrong word forms, verb tense/agreement,\n   missing or wrong articles/prepositions, and punctuation that changes meaning.\n2. {rule}\n3. Keep the writer's meaning, tone, formality, slang, emojis, names, @mentions,\n   hashtags, URLs, numbers, code and line breaks exactly as they are.\n4. Do not add new information. Do not make the text longer than needed.\n5. If the text is not English, set has_error to false, return it unchanged, and return\n   an empty alternatives array.\n{alt_rule}\n7. Respond with ONLY a JSON object, no markdown, no commentary, in this exact shape:\n{{\"has_error\": boolean, \"severity\": \"none\" | \"minor\" | \"major\", \"corrected\": string, \"alternatives\": [string, ...]}}"
    )
}

pub fn user_prompt(text: &str) -> String {
    format!("Text:\n<<<\n{text}\n>>>")
}

/// Prompt for the built-in 1.2B model, chosen by benchmark (see README "Built-in model").
/// Plain "Corrected:/Alternative N:" lines instead of JSON: fewer output tokens, no escaping,
/// and the model writes the fix before anything else. has_error/severity are computed in code.
pub fn local_system_prompt(sens: Sensitivity) -> String {
    let casual = match sens {
        Sensitivity::MajorOnly => "Lowercase starts, a missing final period and contractions are fine.",
        Sensitivity::All => "Also fix capitalisation and missing end punctuation.",
    };
    format!(
        "You are a grammar correction tool for chat messages and emails.\n\
Fix only real mistakes: misspelled words, wrong word forms, verb agreement or tense, plural after numbers, missing small words (a, the, to, is). Make the smallest possible edits.\n\
Keep everything else exactly as written: every other word, slang and chat words (u, ur, pls, btw, lol, gonna, you guys), emojis, names, @mentions, URLs, numbers and line breaks.\n\
{casual}\n\
Never rewrite, reorder or delete correct words. If there are no mistakes, copy the text exactly.\n\
Reply in exactly this format, no explanations:\n\
Corrected: <fixed text>\n\
Alternative 1: <natural rewrite>\n\
Alternative 2: <another natural rewrite>"
    )
}

/// Two demonstrations: one real fix with alternatives, one correct casual message copied as is.
pub const LOCAL_SHOTS: &[(&str, &str)] = &[
    (
        "Fix the grammar:\nmy freind are coming at 7, we will eat pizza \u{1F355}",
        "Corrected: my friend is coming at 7, we will eat pizza \u{1F355}\nAlternative 1: My friend is coming over at 7 and we're having pizza \u{1F355}\nAlternative 2: My friend will be here at 7, and we'll eat pizza \u{1F355}",
    ),
    (
        "Fix the grammar:\nok see u tmrw at the office",
        "Corrected: ok see u tmrw at the office\nAlternative 1: Okay, see you tomorrow at the office.\nAlternative 2: Sounds good, see you at the office tomorrow.",
    ),
];

pub fn local_user_prompt(text: &str) -> String {
    format!("Fix the grammar:\n{text}")
}

pub const RETRY_NUDGE: &str = "That was not valid JSON. Reply with only the JSON object.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_prompt_contains_rules() {
        let p = system_prompt(3, Sensitivity::MajorOnly);
        assert!(p.contains("Also write 3 alternative versions"));
        assert!(p.contains("Ignore minor issues"));
        assert!(p.ends_with("\"alternatives\": [string, ...]}"));
        let p = system_prompt(2, Sensitivity::All);
        assert!(p.contains("Also fix minor issues"));
        assert!(system_prompt(0, Sensitivity::All).contains("empty alternatives array"));
    }

    #[test]
    fn user_prompt_shape() {
        assert_eq!(user_prompt("hi"), "Text:\n<<<\nhi\n>>>");
    }
}

/// A name folded for matching: lowercase letters and digits only, so "Tear Of The Goddess",
/// "tear of the goddess" and "Tear-of-the-Goddess" agree, as do "K/DA Akali" and "KDA Akali",
/// and "Kai'Sa" and "Kaisa". Two names that fold the same are the same name.
pub fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_keys_ignore_case_spaces_and_punctuation() {
        assert_eq!(name_key("Kai'Sa"), name_key("kaisa"));
        assert_eq!(name_key("K/DA Akali"), name_key("kda akali"));
        assert_eq!(
            name_key("Tear Of The Goddess"),
            name_key("Tear-of-the-Goddess")
        );
        assert_eq!(name_key(" - "), "");
    }
}

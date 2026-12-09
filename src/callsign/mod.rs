use regex::Regex;
use std::str::FromStr;

pub struct Callsign {
    pub prefix: String,
    pub region: i32,
    pub suffix: String,
}

impl From<String> for Callsign {
    fn from(s: String) -> Self {
        // Callsign in the format X[X]NX[XX]
        let re = Regex::new(r"^[A-Z0-9]{1,2}[0-9][A-Z]{1,4}$").unwrap();
        let captures = re.captures(&s).unwrap();
        Self {
            prefix: captures[0].to_string(),
            region: captures[1].to_string().parse().unwrap(),
            suffix: captures[2].to_string(),
        }
    }
}

impl TryFrom<String> for Callsign {
    type Error = String;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        let re = Regex::new(r"^[A-Z0-9]{1,2}[0-9][A-Z]{1,4}$").unwrap();
        if !re.is_match(&s) {
            return Err("Invalid callsign".to_string());
        }
        Ok(Self::from(s))
    }
}

impl AsRef<str> for Callsign {
    fn as_ref(&self) -> &str {
        &format!("{}{}{}", self.prefix, self.region, self.suffix)
    }
}

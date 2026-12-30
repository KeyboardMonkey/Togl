//! The currency converter: reading the rate table and doing the sums.
//!
//! The table comes from api.frankfurter.dev as a whole, so no amount and no
//! chosen currency ever leaves the PC. It also lists crypto assets and metals;
//! only the currencies below are taken from it.

/// The currencies on offer, sorted by code.
pub const CURRENCIES: [(&str, &str); 48] = [
    ("AED", "UAE dirham"),
    ("ARS", "Argentine peso"),
    ("AUD", "Australian dollar"),
    ("BDT", "Bangladeshi taka"),
    ("BHD", "Bahraini dinar"),
    ("BRL", "Brazilian real"),
    ("CAD", "Canadian dollar"),
    ("CHF", "Swiss franc"),
    ("CLP", "Chilean peso"),
    ("CNY", "Chinese yuan"),
    ("COP", "Colombian peso"),
    ("CZK", "Czech koruna"),
    ("DKK", "Danish krone"),
    ("EGP", "Egyptian pound"),
    ("EUR", "Euro"),
    ("GBP", "British pound"),
    ("HKD", "Hong Kong dollar"),
    ("HUF", "Hungarian forint"),
    ("IDR", "Indonesian rupiah"),
    ("ILS", "Israeli shekel"),
    ("INR", "Indian rupee"),
    ("ISK", "Icelandic krona"),
    ("JOD", "Jordanian dinar"),
    ("JPY", "Japanese yen"),
    ("KES", "Kenyan shilling"),
    ("KRW", "South Korean won"),
    ("KWD", "Kuwaiti dinar"),
    ("LKR", "Sri Lankan rupee"),
    ("MAD", "Moroccan dirham"),
    ("MXN", "Mexican peso"),
    ("MYR", "Malaysian ringgit"),
    ("NGN", "Nigerian naira"),
    ("NOK", "Norwegian krone"),
    ("NZD", "New Zealand dollar"),
    ("OMR", "Omani rial"),
    ("PHP", "Philippine peso"),
    ("PKR", "Pakistani rupee"),
    ("PLN", "Polish zloty"),
    ("QAR", "Qatari riyal"),
    ("RON", "Romanian leu"),
    ("SAR", "Saudi riyal"),
    ("SEK", "Swedish krona"),
    ("SGD", "Singapore dollar"),
    ("THB", "Thai baht"),
    ("TRY", "Turkish lira"),
    ("USD", "US dollar"),
    ("VND", "Vietnamese dong"),
    ("ZAR", "South African rand"),
];

/// The largest answer Togl accepts.
pub const MAX_ANSWER: usize = 64 * 1024;

pub fn known(code: &str) -> bool {
    CURRENCIES.iter().any(|(c, _)| *c == code)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rate {
    pub code: &'static str,
    /// How much of this currency one euro buys.
    pub per_euro: f64,
    /// Day of the rate, `YYYY-MM-DD`.
    pub date: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rates {
    pub list: Vec<Rate>,
}

fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

fn sound(rate: f64) -> bool {
    rate.is_finite() && rate > 0.0 && rate < 1e12
}

impl Rates {
    fn add(&mut self, code: &str, per_euro: f64, date: &str) {
        let Some((code, _)) = CURRENCIES.iter().find(|(c, _)| *c == code) else { return };
        // Whatever a table says, a euro is a euro.
        let per_euro = if *code == *"EUR" { 1.0 } else { per_euro };
        if sound(per_euro) && is_date(date) && self.get(code).is_none() {
            self.list.push(Rate { code, per_euro, date: date.into() });
        }
    }

    pub fn get(&self, code: &str) -> Option<&Rate> {
        self.list.iter().find(|r| r.code == code)
    }

    /// Reads the service's answer. `None` when it is not the expected table.
    pub fn from_json(body: &[u8]) -> Option<Rates> {
        if body.len() > MAX_ANSWER {
            return None;
        }
        let value: serde_json::Value = serde_json::from_slice(body).ok()?;
        let mut rates = Rates::default();
        for row in value.as_array()? {
            if row.get("base")?.as_str()? != "EUR" {
                return None;
            }
            rates.add(row.get("quote")?.as_str()?, row.get("rate")?.as_f64()?, row.get("date")?.as_str()?);
        }
        let newest = rates.list.iter().map(|r| r.date.clone()).max()?;
        rates.add("EUR", 1.0, &newest);
        Some(rates)
    }

    /// The saved copy: when it was fetched (Unix time), then one rate a line.
    pub fn to_text(&self, fetched: u64) -> String {
        let mut t = format!("fetched={fetched}\r\n");
        for r in &self.list {
            t += &format!("{}={},{}\r\n", r.code, r.per_euro, r.date);
        }
        t
    }

    pub fn from_text(text: &str) -> (Rates, u64) {
        let mut rates = Rates::default();
        let mut fetched = 0;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            if k == "fetched" {
                fetched = v.trim().parse().unwrap_or(0);
            } else if let Some((rate, date)) = v.split_once(',') {
                if let Ok(rate) = rate.parse() {
                    rates.add(k, rate, date.trim());
                }
            }
        }
        (rates, fetched)
    }

    /// The converted amount and the day of the older of the two rates.
    pub fn convert(&self, amount: f64, from: &str, to: &str) -> Option<(f64, String)> {
        let (a, b) = (self.get(from)?, self.get(to)?);
        Some((amount / a.per_euro * b.per_euro, a.date.clone().min(b.date.clone())))
    }
}

/// Reads what the user typed. Both `12.5` and `12,5` are fine.
pub fn parse_amount(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".");
    if t.len() > 12 || !t.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// One key typed into the amount field. Anything that would not leave a number
/// is ignored.
pub fn type_amount(text: &mut String, c: char) {
    match c {
        '\u{8}' => {
            text.pop();
        }
        '0'..='9' if text.len() < 12 => text.push(c),
        '.' | ',' if text.len() < 12 && !text.contains(['.', ',']) => {
            if text.is_empty() {
                text.push('0');
            }
            text.push(c);
        }
        _ => {}
    }
}

/// `1234567.891` becomes `1,234,567.89`; small amounts keep more digits.
pub fn format_amount(v: f64) -> String {
    let decimals = if v != 0.0 && v.abs() < 1.0 { 4 } else { 2 };
    let plain = format!("{v:.decimals$}");
    let (whole, frac) = plain.split_once('.').unwrap_or((&plain, ""));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{out}.{frac}")
}

/// `2026-12-30` becomes `30 Dec 2026`.
pub fn format_date(date: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if !is_date(date) {
        return String::new();
    }
    let month = date[5..7].parse::<usize>().ok().and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    match month {
        Some(m) => format!("{} {m} {}", date[8..].trim_start_matches('0'), &date[..4]),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"[{"date":"2026-12-29","base":"EUR","quote":"AAVE","rate":0.011773},
        {"date":"2026-12-30","base":"EUR","quote":"USD","rate":1.0672},
        {"date":"2026-12-29","base":"EUR","quote":"PKR","rate":295.19}]"#;

    #[test]
    fn list_is_sorted_and_unique() {
        assert!(CURRENCIES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn takes_currencies_and_leaves_crypto() {
        let r = Rates::from_json(ANSWER.as_bytes()).unwrap();
        assert_eq!(r.list.len(), 3);
        assert!(r.get("AAVE").is_none());
        let (v, date) = r.convert(100.0, "EUR", "USD").unwrap();
        assert_eq!((format_amount(v).as_str(), date.as_str()), ("106.72", "2026-12-30"));
        assert_eq!(r.convert(1.0, "USD", "PKR").unwrap().1, "2026-12-29");
        assert!(r.convert(1.0, "USD", "GBP").is_none());
    }

    #[test]
    fn refuses_unexpected_answers() {
        for bad in ["", "{}", "[]", "[1]", r#"[{"date":"2026-12-30","base":"USD","quote":"EUR","rate":1}]"#] {
            assert!(Rates::from_json(bad.as_bytes()).is_none(), "{bad}");
        }
        assert!(Rates::from_json(&vec![b' '; MAX_ANSWER + 1]).is_none());
        let zero = r#"[{"date":"2026-12-30","base":"EUR","quote":"USD","rate":0}]"#;
        assert!(Rates::from_json(zero.as_bytes()).is_none());
    }

    #[test]
    fn saved_copy_round_trips() {
        let r = Rates::from_json(ANSWER.as_bytes()).unwrap();
        assert_eq!(Rates::from_text(&r.to_text(77)), (r, 77));
        assert_eq!(Rates::from_text("USD=x,2026-12-30\nfetched=\nGBP=1").0, Rates::default());
    }

    #[test]
    fn typing_an_amount() {
        let mut t = String::new();
        for c in ",5.x7".chars() {
            type_amount(&mut t, c);
        }
        assert_eq!(t, "0,57");
        assert_eq!(parse_amount(&t), Some(0.57));
        type_amount(&mut t, '\u{8}');
        assert_eq!(t, "0,5");
        assert_eq!(parse_amount(""), None);
        assert_eq!(parse_amount("1e5"), None);
        assert_eq!(parse_amount("-1"), None);
    }

    #[test]
    fn formatting() {
        assert_eq!(format_amount(1234567.891), "1,234,567.89");
        assert_eq!(format_amount(100.0), "100.00");
        assert_eq!(format_amount(0.01234), "0.0123");
        assert_eq!(format_date("2026-12-03"), "3 Dec 2026");
        assert_eq!(format_date("2026-13-03"), "");
        assert_eq!(format_date("ab"), "");
    }
}

//! The cities the second and third clock can show, with the names Windows
//! gives their time zones.

#[derive(Debug, PartialEq, Eq)]
pub struct City {
    pub name: &'static str,
    pub zone: &'static str,
}

const fn city(name: &'static str, zone: &'static str) -> City {
    City { name, zone }
}

pub const CITIES: [City; 54] = [
    city("Abu Dhabi", "Arabian Standard Time"),
    city("Amsterdam", "W. Europe Standard Time"),
    city("Anchorage", "Alaskan Standard Time"),
    city("Athens", "GTB Standard Time"),
    city("Auckland", "New Zealand Standard Time"),
    city("Baghdad", "Arabic Standard Time"),
    city("Bangkok", "SE Asia Standard Time"),
    city("Beijing", "China Standard Time"),
    city("Berlin", "W. Europe Standard Time"),
    city("Bogota", "SA Pacific Standard Time"),
    city("Buenos Aires", "Argentina Standard Time"),
    city("Cairo", "Egypt Standard Time"),
    city("Chicago", "Central Standard Time"),
    city("Delhi", "India Standard Time"),
    city("Denver", "Mountain Standard Time"),
    city("Dhaka", "Bangladesh Standard Time"),
    city("Dubai", "Arabian Standard Time"),
    city("Dublin", "GMT Standard Time"),
    city("Helsinki", "FLE Standard Time"),
    city("Hong Kong", "China Standard Time"),
    city("Honolulu", "Hawaiian Standard Time"),
    city("Istanbul", "Turkey Standard Time"),
    city("Jakarta", "SE Asia Standard Time"),
    city("Johannesburg", "South Africa Standard Time"),
    city("Kabul", "Afghanistan Standard Time"),
    city("Karachi", "Pakistan Standard Time"),
    city("Kathmandu", "Nepal Standard Time"),
    city("Kyiv", "FLE Standard Time"),
    city("Lagos", "W. Central Africa Standard Time"),
    city("Lisbon", "GMT Standard Time"),
    city("London", "GMT Standard Time"),
    city("Los Angeles", "Pacific Standard Time"),
    city("Madrid", "Romance Standard Time"),
    city("Mexico City", "Central Standard Time (Mexico)"),
    city("Moscow", "Russian Standard Time"),
    city("Nairobi", "E. Africa Standard Time"),
    city("New York", "Eastern Standard Time"),
    city("Paris", "Romance Standard Time"),
    city("Phoenix", "US Mountain Standard Time"),
    city("Riyadh", "Arab Standard Time"),
    city("Rome", "W. Europe Standard Time"),
    city("Santiago", "Pacific SA Standard Time"),
    city("Sao Paulo", "E. South America Standard Time"),
    city("Seoul", "Korea Standard Time"),
    city("Singapore", "Singapore Standard Time"),
    city("Stockholm", "W. Europe Standard Time"),
    city("Sydney", "AUS Eastern Standard Time"),
    city("Tehran", "Iran Standard Time"),
    city("Tokyo", "Tokyo Standard Time"),
    city("Toronto", "Eastern Standard Time"),
    city("UTC", "UTC"),
    city("Vienna", "W. Europe Standard Time"),
    city("Warsaw", "Central European Standard Time"),
    city("Zurich", "W. Europe Standard Time"),
];

pub fn find(name: &str) -> Option<&'static City> {
    CITIES.iter().find(|c| c.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cities_are_sorted_and_unique() {
        assert!(CITIES.windows(2).all(|w| w[0].name < w[1].name));
        assert_eq!(find("Tokyo").map(|c| c.zone), Some("Tokyo Standard Time"));
        assert_eq!(find("Atlantis"), None);
    }
}

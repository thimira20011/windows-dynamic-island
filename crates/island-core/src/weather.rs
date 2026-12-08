//! Keyless Open-Meteo weather forecast & geocoding client (zero unsafe, SQLite-cache friendly).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};

/// Geographic coordinates and human label for a weather city.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherLocation {
    pub name: String,
    pub region: String,
    pub country: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Single upcoming hour forecast entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherHourly {
    pub time_label: String,
    pub temp_c: f32,
    pub icon: String,
    pub precip_prob: u8,
}

/// Single upcoming day forecast entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherDaily {
    pub day_label: String,
    pub min_c: f32,
    pub max_c: f32,
    pub icon: String,
    pub precip_prob: u8,
}

/// Complete cached weather payload shared between Rust and the Weather tab / compact pill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherSnapshot {
    pub location: WeatherLocation,
    pub temp_c: f32,
    pub feels_like_c: f32,
    pub humidity: u8,
    pub wind_kmh: f32,
    pub condition_label: String,
    pub icon: String,
    pub is_day: bool,
    pub hourly: Vec<WeatherHourly>,
    pub daily: Vec<WeatherDaily>,
    pub fetched_at: i64,
}

/// Maps a WMO weather interpretation code (`0..=99`) to `(human_label, icon_key)`.
#[must_use]
pub const fn wmo_code_to_meta(code: u16) -> (&'static str, &'static str) {
    match code {
        0 => ("Clear sky", "clear"),
        1 | 2 => ("Partly cloudy", "partlyCloudy"),
        3 => ("Overcast", "cloudy"),
        45 | 48 => ("Fog", "fog"),
        51 | 53 | 55 | 56 | 57 => ("Drizzle", "rain"),
        61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => ("Rain", "rain"),
        71 | 73 | 75 | 77 | 85 | 86 => ("Snow", "snow"),
        95 | 96 | 99 => ("Thunderstorm", "storm"),
        _ => ("Cloudy", "cloudy"),
    }
}

fn build_http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("WindowsDynamicIsland/0.5")
        .build()
        .map_err(|e| IslandError::Network(e.to_string()))
}

#[derive(Deserialize)]
struct GeoResponse {
    results: Option<Vec<GeoHit>>,
}

#[derive(Deserialize)]
struct GeoHit {
    name: String,
    admin1: Option<String>,
    country: Option<String>,
    latitude: f64,
    longitude: f64,
}

/// Searches cities using the keyless Open-Meteo Geocoding API.
///
/// # Errors
///
/// Returns [`IslandError::Network`] on HTTP or decoding failure.
pub async fn search_weather_cities(query: &str) -> Result<Vec<WeatherLocation>> {
    let trimmed = query.trim();
    if trimmed.len() < 2 {
        return Ok(Vec::new());
    }
    let client = build_http_client()?;
    let resp: GeoResponse = client
        .get("https://geocoding-api.open-meteo.com/v1/search")
        .query(&[
            ("name", trimmed),
            ("count", "6"),
            ("language", "en"),
            ("format", "json"),
        ])
        .send()
        .await
        .map_err(|e| IslandError::Network(e.to_string()))?
        .json()
        .await
        .map_err(|e| IslandError::Network(e.to_string()))?;

    Ok(resp
        .results
        .unwrap_or_default()
        .into_iter()
        .map(|h| WeatherLocation {
            name: h.name,
            region: h.admin1.unwrap_or_default(),
            country: h.country.unwrap_or_default(),
            latitude: h.latitude,
            longitude: h.longitude,
        })
        .collect())
}

#[derive(Deserialize)]
struct IpGeoResponse {
    success: Option<bool>,
    city: Option<String>,
    region: Option<String>,
    country: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

/// Resolves an approximate city from public IP (no API key) when no city is saved yet.
pub async fn geolocate_city_by_ip() -> Option<WeatherLocation> {
    let client = build_http_client().ok()?;
    let resp: IpGeoResponse = client
        .get("https://ipwho.is/")
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    if resp.success == Some(false) {
        return None;
    }
    Some(WeatherLocation {
        name: resp.city.filter(|s| !s.is_empty())?,
        region: resp.region.unwrap_or_default(),
        country: resp.country.unwrap_or_default(),
        latitude: resp.latitude?,
        longitude: resp.longitude?,
    })
}

#[derive(Deserialize)]
struct ForecastResponse {
    current: CurrentBlock,
    hourly: HourlyBlock,
    daily: DailyBlock,
}

#[derive(Deserialize)]
struct CurrentBlock {
    time: String,
    temperature_2m: f32,
    relative_humidity_2m: Option<f32>,
    apparent_temperature: Option<f32>,
    is_day: Option<u8>,
    weather_code: Option<u16>,
    wind_speed_10m: Option<f32>,
}

#[derive(Deserialize)]
struct HourlyBlock {
    time: Vec<String>,
    temperature_2m: Vec<f32>,
    precipitation_probability: Option<Vec<Option<u8>>>,
    weather_code: Vec<u16>,
}

#[derive(Deserialize)]
struct DailyBlock {
    time: Vec<String>,
    weather_code: Vec<u16>,
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
    precipitation_probability_max: Option<Vec<Option<u8>>>,
}

/// Fetches current, hourly, and 7-day weather forecast from Open-Meteo (zero API key required).
///
/// # Errors
///
/// Returns [`IslandError::Network`] if the request or JSON parse fails.
pub async fn fetch_open_meteo_weather(location: &WeatherLocation) -> Result<WeatherSnapshot> {
    let client = build_http_client()?;
    let lat = format!("{:.4}", location.latitude);
    let lon = format!("{:.4}", location.longitude);

    let raw = client
        .get("https://api.open-meteo.com/v1/forecast")
        .query(&[
            ("latitude", lat.as_str()),
            ("longitude", lon.as_str()),
            (
                "current",
                "temperature_2m,relative_humidity_2m,apparent_temperature,is_day,weather_code,wind_speed_10m",
            ),
            (
                "hourly",
                "temperature_2m,precipitation_probability,weather_code",
            ),
            (
                "daily",
                "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max",
            ),
            ("timezone", "auto"),
            ("forecast_days", "7"),
        ])
        .send()
        .await
        .map_err(|e| IslandError::Network(e.to_string()))?
        .text()
        .await
        .map_err(|e| IslandError::Network(e.to_string()))?;

    parse_open_meteo_response(&raw, location, chrono::Utc::now().timestamp())
}

/// Pure JSON parser for Open-Meteo `/v1/forecast` responses.
///
/// # Errors
///
/// Returns [`IslandError::Serialization`] if the JSON structure is invalid.
pub fn parse_open_meteo_response(
    json: &str,
    location: &WeatherLocation,
    fetched_at: i64,
) -> Result<WeatherSnapshot> {
    let parsed: ForecastResponse = serde_json::from_str(json)?;
    let code = parsed.current.weather_code.unwrap_or(0);
    let (label, icon) = wmo_code_to_meta(code);

    // Find the first hourly slot at or after `current.time` (ISO strings compare lexicographically).
    let start_idx = parsed
        .hourly
        .time
        .iter()
        .position(|t| t.as_str() >= parsed.current.time.as_str())
        .unwrap_or(0);

    let mut hourly = Vec::with_capacity(8);
    for idx in start_idx..(start_idx + 8).min(parsed.hourly.time.len()) {
        let time_str = &parsed.hourly.time[idx];
        let time_label = time_str
            .split('T')
            .nth(1)
            .unwrap_or(time_str.as_str())
            .to_owned();
        let temp_c = parsed
            .hourly
            .temperature_2m
            .get(idx)
            .copied()
            .unwrap_or(0.0);
        let hcode = parsed.hourly.weather_code.get(idx).copied().unwrap_or(0);
        let (_, hicon) = wmo_code_to_meta(hcode);
        let precip_prob = parsed
            .hourly
            .precipitation_probability
            .as_ref()
            .and_then(|v| v.get(idx))
            .and_then(|o| *o)
            .unwrap_or(0);
        hourly.push(WeatherHourly {
            time_label,
            temp_c,
            icon: hicon.to_owned(),
            precip_prob,
        });
    }

    let mut daily = Vec::with_capacity(7);
    for idx in 0..parsed.daily.time.len().min(7) {
        let day_str = &parsed.daily.time[idx];
        let day_label = if idx == 0 {
            "Today".to_owned()
        } else {
            chrono::NaiveDate::parse_from_str(day_str, "%Y-%m-%d")
                .map_or_else(|_| day_str.clone(), |d| d.format("%a").to_string())
        };
        let dcode = parsed.daily.weather_code.get(idx).copied().unwrap_or(0);
        let (_, dicon) = wmo_code_to_meta(dcode);
        let min_c = parsed
            .daily
            .temperature_2m_min
            .get(idx)
            .copied()
            .unwrap_or(0.0);
        let max_c = parsed
            .daily
            .temperature_2m_max
            .get(idx)
            .copied()
            .unwrap_or(0.0);
        let precip_prob = parsed
            .daily
            .precipitation_probability_max
            .as_ref()
            .and_then(|v| v.get(idx))
            .and_then(|o| *o)
            .unwrap_or(0);
        daily.push(WeatherDaily {
            day_label,
            min_c,
            max_c,
            icon: dicon.to_owned(),
            precip_prob,
        });
    }

    Ok(WeatherSnapshot {
        location: location.clone(),
        temp_c: parsed.current.temperature_2m,
        feels_like_c: parsed
            .current
            .apparent_temperature
            .unwrap_or(parsed.current.temperature_2m),
        humidity: parsed
            .current
            .relative_humidity_2m
            .unwrap_or(0.0)
            .round()
            .clamp(0.0, 100.0) as u8,
        wind_kmh: parsed.current.wind_speed_10m.unwrap_or(0.0),
        condition_label: label.to_owned(),
        icon: icon.to_owned(),
        is_day: parsed.current.is_day.unwrap_or(1) != 0,
        hourly,
        daily,
        fetched_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_open_meteo_forecast_payload() -> Result<()> {
        let sample = r#"{
            "current": {
                "time": "2026-12-08T14:00",
                "temperature_2m": 29.4,
                "relative_humidity_2m": 74.0,
                "apparent_temperature": 32.1,
                "is_day": 1,
                "weather_code": 2,
                "wind_speed_10m": 12.5
            },
            "hourly": {
                "time": ["2026-12-08T13:00", "2026-12-08T14:00", "2026-12-08T15:00"],
                "temperature_2m": [28.9, 29.4, 29.8],
                "precipitation_probability": [10, 20, 40],
                "weather_code": [1, 2, 61]
            },
            "daily": {
                "time": ["2026-12-08", "2026-12-09"],
                "weather_code": [2, 95],
                "temperature_2m_max": [31.0, 30.2],
                "temperature_2m_min": [24.5, 24.0],
                "precipitation_probability_max": [30, 80]
            }
        }"#;
        let loc = WeatherLocation {
            name: "Colombo".into(),
            region: "Western".into(),
            country: "Sri Lanka".into(),
            latitude: 6.9271,
            longitude: 79.8612,
        };
        let snap = parse_open_meteo_response(sample, &loc, 1_796_700_000)?;
        assert_eq!(snap.condition_label, "Partly cloudy");
        assert_eq!(snap.icon, "partlyCloudy");
        assert_eq!(snap.humidity, 74);
        assert_eq!(snap.hourly.len(), 2);
        assert_eq!(snap.hourly[0].time_label, "14:00");
        assert_eq!(snap.daily[0].day_label, "Today");
        assert_eq!(snap.daily[1].icon, "storm");
        Ok(())
    }
}

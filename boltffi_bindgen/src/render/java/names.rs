/// Java naming conventions for generated code.
pub struct NamingConvention;

impl NamingConvention {
    /// Convert snake_case to PascalCase for Java class names.
    pub fn class_name(name: &str) -> String {
        name.split('_')
            .map(|word| {
                let mut chars = word.chars();
                match chars.next() {
                    None => String::new(),
                    Some(first) => first.to_uppercase().chain(chars).collect(),
                }
            })
            .collect()
    }

    /// Convert snake_case to camelCase for Java method/field names.
    pub fn method_name(name: &str) -> String {
        let parts: Vec<&str> = name.split('_').collect();
        if parts.is_empty() {
            return String::new();
        }

        let mut result = parts[0].to_string();
        for part in &parts[1..] {
            let mut chars = part.chars();
            if let Some(first) = chars.next() {
                result.push_str(&first.to_uppercase().to_string());
                result.push_str(&chars.collect::<String>());
            }
        }
        result
    }

    /// Convert to SCREAMING_SNAKE_CASE for constants.
    pub fn constant_name(name: &str) -> String {
        name.to_uppercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_class_name() {
        assert_eq!(NamingConvention::class_name("sensor_reading"), "SensorReading");
        assert_eq!(NamingConvention::class_name("http_client"), "HttpClient");
        assert_eq!(NamingConvention::class_name("value"), "Value");
    }

    #[test]
    fn test_method_name() {
        assert_eq!(NamingConvention::method_name("get_value"), "getValue");
        assert_eq!(NamingConvention::method_name("fetch_data"), "fetchData");
        assert_eq!(NamingConvention::method_name("read"), "read");
    }

    #[test]
    fn test_constant_name() {
        assert_eq!(NamingConvention::constant_name("max_size"), "MAX_SIZE");
        assert_eq!(NamingConvention::constant_name("default_value"), "DEFAULT_VALUE");
    }
}

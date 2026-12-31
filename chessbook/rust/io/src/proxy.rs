//! The proxy the system has for an address, for a program that asks for itself.
//! The plugins have Python ask, which knows as much.

use std::env;

/// What the system says about proxies.
#[derive(Debug, Default, PartialEq, Eq)]
struct Settings {
    /// By scheme, `http` or `https`.
    proxies: Vec<(String, String)>,
    /// The hosts that are reached without one; `*` stands for anything.
    direct: Vec<String>,
    /// Whether a name without a dot is one of them.
    has_local_direct: bool,
}

/// The proxy to reach `url` through, or an empty text for none. A service on
/// this machine is never reached through one.
pub fn proxy_for(url: &str) -> String {
    let own =
        of_environment(env::vars_os().filter_map(|(name, value)| {
            Some((name.into_string().ok()?, value.into_string().ok()?))
        }));
    let settings = if own.proxies.is_empty() { of_system() } else { own };
    settings.choose(url).unwrap_or_default().to_string()
}

impl Settings {
    fn add(&mut self, scheme: &str, address: &str) {
        let address = address.trim();
        if !address.is_empty() {
            let address = if address.contains("://") {
                address.to_string()
            } else {
                format!("http://{address}")
            };
            self.proxies.push((scheme.into(), address));
        }
    }

    fn choose(&self, url: &str) -> Option<&str> {
        let (scheme, rest) = url.split_once("://")?;
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let host = host.rsplit('@').next().unwrap_or_default().to_lowercase();
        let host = match host.strip_prefix('[') {
            Some(inner) => inner.split(']').next().unwrap_or_default(),
            None => host.split(':').next().unwrap_or_default(),
        };
        let is_here = host == "localhost" || host == "::1" || host.starts_with("127.");
        let is_direct = is_here
            || (self.has_local_direct && !host.contains(['.', ':']))
            || self.direct.iter().any(|pattern| fits(host, pattern));
        let found = self.proxies.iter().find(|(own, _)| own == scheme);
        found.filter(|_| !is_direct).map(|(_, address)| address.as_str())
    }
}

/// Whether `host` is what `pattern` says, whose `*` stands for anything.
fn fits(host: &str, pattern: &str) -> bool {
    let Some((head, tail)) = pattern.split_once('*') else { return host == pattern };
    let Some(rest) = host.strip_prefix(head) else { return false };
    let mut starts = rest.char_indices().map(|(at, _)| at).chain([rest.len()]);
    starts.any(|at| fits(&rest[at..], tail))
}

/// `https_proxy` and the others, in capitals or not; the small ones win.
fn of_environment(variables: impl Iterator<Item = (String, String)>) -> Settings {
    let mut variables: Vec<_> = variables.collect();
    variables.sort_by_key(|(name, _)| name.chars().any(char::is_uppercase));
    let value = |wanted: &str| {
        let found = variables.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted));
        found.map_or("", |(_, value)| value.as_str())
    };
    let mut settings = Settings::default();
    for scheme in ["http", "https"] {
        settings.add(scheme, value(&format!("{scheme}_proxy")));
    }
    for name in value("no_proxy").split(',') {
        let name = name.trim().trim_start_matches('.').to_lowercase();
        if !name.is_empty() {
            settings.direct.push(format!("*.{name}"));
            settings.direct.push(name);
        }
    }
    settings
}

/// The way Windows writes them: one for all, or `http=a:1;https=b:2`.
#[cfg(any(windows, test))]
fn of_windows(server: &str, direct: &str) -> Settings {
    let mut settings = Settings::default();
    if server.contains('=') {
        let parts: Vec<_> = server.split(';').filter_map(|part| part.split_once('=')).collect();
        for scheme in ["http", "https"] {
            if let Some((_, address)) = parts.iter().find(|(own, _)| own.trim() == scheme) {
                settings.add(scheme, address);
            }
        }
    } else {
        settings.add("http", server);
        settings.add("https", server);
    }
    for name in direct.split(';').map(|name| name.trim().to_lowercase()) {
        match name.as_str() {
            "" => {}
            "<local>" => settings.has_local_direct = true,
            _ => settings.direct.push(name),
        }
    }
    settings
}

/// What `scutil --proxy` prints on a Mac.
#[cfg(any(target_os = "macos", test))]
fn of_mac(said: &str) -> Settings {
    let mut settings = Settings::default();
    let lines: Vec<_> = said.lines().filter_map(|line| line.trim().split_once(" : ")).collect();
    let value = |wanted: &str| {
        let found = lines.iter().find(|(name, _)| *name == wanted);
        found.map_or("", |(_, value)| value.trim())
    };
    for (scheme, name) in [("http", "HTTP"), ("https", "HTTPS")] {
        let host = value(&format!("{name}Proxy"));
        if value(&format!("{name}Enable")) == "1" && !host.is_empty() {
            settings.add(scheme, &format!("{host}:{}", value(&format!("{name}Port"))));
        }
    }
    settings.has_local_direct = value("ExcludeSimpleHostnames") == "1";
    // The exceptions are the only numbered lines.
    let direct = lines.iter().filter(|(name, _)| name.bytes().all(|c| c.is_ascii_digit()));
    settings.direct = direct.map(|(_, host)| host.trim().to_lowercase()).collect();
    settings
}

#[cfg(windows)]
fn of_system() -> Settings {
    if registry::number("ProxyEnable") != Some(1) {
        return Settings::default();
    }
    let text = |name| registry::text(name).unwrap_or_default();
    of_windows(&text("ProxyServer"), &text("ProxyOverride"))
}

#[cfg(target_os = "macos")]
fn of_system() -> Settings {
    let said = std::process::Command::new("/usr/sbin/scutil").arg("--proxy").output();
    said.map_or_else(|_| Settings::default(), |said| of_mac(&String::from_utf8_lossy(&said.stdout)))
}

/// Elsewhere there is only the environment.
#[cfg(not(any(windows, target_os = "macos")))]
fn of_system() -> Settings {
    Settings::default()
}

#[cfg(windows)]
mod registry {
    use std::ptr::null_mut;

    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };

    const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// A value of the settings, in units of 16 bits.
    fn value(name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u16>> {
        let (key, name) = (wide(KEY), wide(name));
        let read = |data: *mut u16, size: &mut u32| {
            // SAFETY: both names end in zero, and `data` is null or has `size`
            // bytes, which the call does not write beyond.
            let status = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    kind,
                    null_mut(),
                    data.cast(),
                    size,
                )
            };
            (status == 0).then_some(())
        };
        let mut size = 0;
        read(null_mut(), &mut size)?;
        let mut data = vec![0u16; (size as usize).div_ceil(2)];
        read(data.as_mut_ptr(), &mut size)?;
        data.truncate(size as usize / 2);
        Some(data)
    }

    pub fn number(name: &str) -> Option<u32> {
        match value(name, RRF_RT_REG_DWORD)?.as_slice() {
            [low, high] => Some(u32::from(*low) | u32::from(*high) << 16),
            _ => None,
        }
    }

    pub fn text(name: &str) -> Option<String> {
        let units = value(name, RRF_RT_REG_SZ)?;
        Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_value_that_is_not_there_is_none() {
            assert_eq!((number("Nada disto"), text("Nada disto")), (None, None));
            // This one every Windows has.
            assert!(number("ProxyEnable").is_none_or(|on| on <= 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE: &str = "https://translate.googleapis.com/translate_a/single";

    #[test]
    fn the_environment_says_which_proxy_and_for_whom() {
        let of = |pairs: &[(&str, &str)]| {
            of_environment(pairs.iter().map(|(name, value)| (name.to_string(), value.to_string())))
        };
        let own = of(&[("HTTPS_PROXY", "http://b:1"), ("https_proxy", "a:2"), ("PATH", "x")]);
        assert_eq!(own.choose(GOOGLE), Some("http://a:2"));
        assert_eq!(own.choose("http://exemplo.org"), None);
        for (direct, proxy) in [
            ("googleapis.com", None),
            ("x, .googleapis.com", None),
            ("*", None),
            ("apis.com", Some("http://a:2")),
        ] {
            let own = of(&[("https_proxy", "a:2"), ("no_proxy", direct)]);
            assert_eq!(own.choose(GOOGLE), proxy, "{direct}");
        }
    }

    #[test]
    fn windows_has_one_for_all_or_one_for_each() {
        let one = of_windows("proxy:8080", "<local>;*.googleapis.com");
        assert_eq!(one.choose("https://api.deepl.com/v2"), Some("http://proxy:8080"));
        assert_eq!(one.choose(GOOGLE), None);
        assert_eq!(one.choose("http://servidor:11434/api"), None);
        let each = of_windows("http=a:1;https=https://b:2;ftp=c:3", "");
        assert_eq!(each.choose("http://x.org"), Some("http://a:1"));
        assert_eq!(each.choose(GOOGLE), Some("https://b:2"));
    }

    #[test]
    fn a_mac_says_it_in_lines() {
        let said = "<dictionary> {\n  ExceptionsList : <array> {\n    0 : *.local\n    \
                    1 : 169.254/16\n  }\n  ExcludeSimpleHostnames : 1\n  HTTPEnable : 0\n  \
                    HTTPProxy : velho\n  HTTPSEnable : 1\n  HTTPSPort : 3128\n  \
                    HTTPSProxy : proxy.casa\n}\n";
        let settings = of_mac(said);
        assert_eq!(settings.choose(GOOGLE), Some("http://proxy.casa:3128"));
        assert_eq!(settings.choose("http://x.org"), None);
        assert_eq!(settings.choose("https://impressora.local/x"), None);
        assert_eq!(settings.choose("https://servidor"), None);
    }

    #[test]
    fn this_machine_is_never_reached_through_one() {
        let settings = of_windows("proxy:1", "");
        for host in ["localhost:11434", "127.0.0.1:80", "[::1]:11434", "LOCALHOST"] {
            assert_eq!(settings.choose(&format!("http://{host}/api")), None, "{host}");
        }
    }
}

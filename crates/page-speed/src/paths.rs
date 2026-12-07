use std::str::FromStr;

use crate::error::PageSpeedError;

/// Request paths whose responses the middleware leave untouched, parsed from a comma-separated
/// list such as `admin/*, reports/*/print`.
///
/// Patterns match the whole path, as Laravel's `$request->is(..)` does: leading and trailing
/// slashes are ignored, `*` matches any run of characters including `/`, and `/` alone is the
/// home page.
///
/// ```
/// use laravel_page_speed::SkipPaths;
///
/// let skip: SkipPaths = "admin/*, /".parse()?;
///
/// assert!(skip.matches("/admin/users/7"));
/// assert!(skip.matches("/"));
/// assert!(!skip.matches("/admin"));
/// # Ok::<(), laravel_page_speed::PageSpeedError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkipPaths(Vec<PathPattern>);

impl SkipPaths {
    /// Whether a request path, such as `/admin/users`, matches any of the patterns.
    #[must_use]
    pub fn matches(&self, path: &str) -> bool {
        let path = normalize(path);
        self.0.iter().any(|pattern| pattern.matches(path))
    }
}

impl FromStr for SkipPaths {
    type Err = PageSpeedError;

    fn from_str(list: &str) -> Result<Self, Self::Err> {
        list.split(',')
            .map(str::trim)
            .filter(|pattern| !pattern.is_empty())
            .map(PathPattern::parse)
            .collect::<Result<_, _>>()
            .map(Self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PathPattern {
    literals: Vec<String>,
}

impl PathPattern {
    fn parse(pattern: &str) -> Result<Self, PageSpeedError> {
        let is_path_character = |character: char| {
            !character.is_whitespace() && !character.is_control() && !matches!(character, '?' | '#')
        };
        if !pattern.chars().all(is_path_character) {
            return Err(PageSpeedError::InvalidSkipPattern {
                pattern: pattern.to_owned(),
            });
        }

        Ok(Self {
            literals: normalize(pattern).split('*').map(str::to_owned).collect(),
        })
    }

    fn matches(&self, path: &str) -> bool {
        let Some((first, rest)) = self.literals.split_first() else {
            return false;
        };
        let Some((last, middle)) = rest.split_last() else {
            return path == first;
        };
        let Some(mut remaining) = path.strip_prefix(first.as_str()) else {
            return false;
        };
        for literal in middle {
            let Some(after) = remaining
                .find(literal.as_str())
                .and_then(|start| remaining.get(start + literal.len()..))
            else {
                return false;
            };
            remaining = after;
        }
        remaining.ends_with(last.as_str())
    }
}

fn normalize(path: &str) -> &str {
    match path.trim_matches('/') {
        "" => "/",
        trimmed => trimmed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skip(list: &str) -> SkipPaths {
        list.parse().unwrap()
    }

    #[test]
    fn a_wildcard_matches_any_run_of_characters_including_slashes() {
        let paths = skip("admin/*");

        assert!(paths.matches("/admin/users"));
        assert!(paths.matches("/admin/users/7/edit"));
        assert!(!paths.matches("/admin/"));
        assert!(!paths.matches("/admin"));
        assert!(!paths.matches("/administrators"));
        assert!(!paths.matches("/blog/admin/x"));
    }

    #[test]
    fn patterns_match_the_whole_path() {
        let paths = skip("reports/*/print, docs");

        assert!(paths.matches("/reports/2026/print"));
        assert!(paths.matches("/reports/a/b/print"));
        assert!(!paths.matches("/reports/2026/print/extra"));
        assert!(paths.matches("/docs"));
        assert!(paths.matches("/docs/"));
        assert!(!paths.matches("/docs/intro"));
    }

    #[test]
    fn a_wildcard_and_its_neighbours_do_not_overlap() {
        let paths = skip("a*a");

        assert!(!paths.matches("/a"));
        assert!(paths.matches("/aa"));
        assert!(paths.matches("/abca"));
    }

    #[test]
    fn a_slash_is_the_home_page_and_a_star_is_everything() {
        assert!(skip("/").matches("/"));
        assert!(!skip("/").matches("/about"));
        assert!(skip("*").matches("/"));
        assert!(skip("*").matches("/anything/at/all"));
    }

    #[test]
    fn an_empty_list_matches_nothing() {
        assert!(!skip("").matches("/"));
        assert!(!skip(" , ,").matches("/admin"));
        assert_eq!(skip(" , ,"), SkipPaths::default());
    }

    #[test]
    fn entries_with_spaces_queries_or_fragments_are_rejected() {
        for list in [
            "admin users",
            "search?q=*",
            "page#top",
            "admin/*, bad\tpath",
        ] {
            assert!(
                matches!(
                    list.parse::<SkipPaths>(),
                    Err(PageSpeedError::InvalidSkipPattern { .. })
                ),
                "{list}"
            );
        }
    }
}

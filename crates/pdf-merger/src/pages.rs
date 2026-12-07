use std::ops::RangeInclusive;

use crate::error::PdfMergeError;

/// Which pages of a document to take, counted from 1 in the order they should appear.
///
/// ```
/// use laravel_pdf_merger::Pages;
///
/// let all = Pages::All;
/// let some = Pages::list([3, 1]);          // page 3, then page 1
/// let span = Pages::range(2..=5);          // pages 2, 3, 4 and 5
/// let text: Pages = "1-3, 7".parse().unwrap(); // pages 1, 2, 3 and 7
/// # let _ = (all, some, span, text);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Pages {
    /// Every page, in the document's own order. The equivalent of `'all'` in
    /// `webklex/laravel-pdfmerger`.
    #[default]
    All,
    /// The listed pages, in the listed order. A page may appear more than once.
    List(Vec<u32>),
}

impl Pages {
    /// The listed pages, in the listed order, such as `Pages::list([1, 3])`.
    pub fn list(pages: impl IntoIterator<Item = u32>) -> Self {
        Self::List(pages.into_iter().collect())
    }

    /// A span of pages, such as `Pages::range(2..=5)`.
    pub fn range(pages: RangeInclusive<u32>) -> Self {
        Self::List(pages.collect())
    }

    /// The page numbers to take from a document of `total` pages, checked against that total.
    pub(crate) fn resolve(&self, total: u32, document: &str) -> Result<Vec<u32>, PdfMergeError> {
        let numbers = match self {
            Self::All => (1..=total).collect::<Vec<_>>(),
            Self::List(list) => list.clone(),
        };

        if numbers.is_empty() {
            return Err(PdfMergeError::EmptySelection {
                document: document.to_owned(),
            });
        }

        if let Some(&page) = numbers.iter().find(|&&page| page == 0 || page > total) {
            return Err(PdfMergeError::PageOutOfRange {
                document: document.to_owned(),
                page,
                total,
            });
        }

        Ok(numbers)
    }
}

impl From<Vec<u32>> for Pages {
    fn from(pages: Vec<u32>) -> Self {
        Self::List(pages)
    }
}

impl<const N: usize> From<[u32; N]> for Pages {
    fn from(pages: [u32; N]) -> Self {
        Self::List(pages.to_vec())
    }
}

impl From<RangeInclusive<u32>> for Pages {
    fn from(pages: RangeInclusive<u32>) -> Self {
        Self::range(pages)
    }
}

impl std::str::FromStr for Pages {
    type Err = PdfMergeError;

    /// Parses `"all"`, a list such as `"1, 3"`, ranges such as `"2-5"`, or a mix: `"1-3, 7"`.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        if text.eq_ignore_ascii_case("all") {
            return Ok(Self::All);
        }

        let invalid = || PdfMergeError::InvalidPages {
            text: text.to_owned(),
        };
        let number = |part: &str| part.trim().parse::<u32>().map_err(|_| invalid());

        let mut pages = Vec::new();
        for part in text.split(',').filter(|part| !part.trim().is_empty()) {
            match part.split_once('-') {
                Some((start, end)) => {
                    let (start, end) = (number(start)?, number(end)?);
                    if start > end {
                        return Err(invalid());
                    }
                    pages.extend(start..=end);
                }
                None => pages.push(number(part)?),
            }
        }

        if pages.is_empty() {
            return Err(invalid());
        }

        Ok(Self::List(pages))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_lists_and_ranges() {
        assert_eq!("all".parse::<Pages>().unwrap(), Pages::All);
        assert_eq!(" ALL ".parse::<Pages>().unwrap(), Pages::All);
        assert_eq!("1, 3".parse::<Pages>().unwrap(), Pages::list([1, 3]));
        assert_eq!("1-3,7".parse::<Pages>().unwrap(), Pages::list([1, 2, 3, 7]));
        assert_eq!("5".parse::<Pages>().unwrap(), Pages::list([5]));
    }

    #[test]
    fn rejects_text_that_is_not_pages() {
        for text in ["", "one", "3-1", "1,,x", "-2"] {
            assert!(text.parse::<Pages>().is_err(), "{text:?} should not parse");
        }
    }

    #[test]
    fn resolves_against_the_page_count() {
        assert_eq!(Pages::All.resolve(3, "a.pdf").unwrap(), vec![1, 2, 3]);
        assert_eq!(
            Pages::list([3, 1, 3]).resolve(3, "a.pdf").unwrap(),
            vec![3, 1, 3]
        );
        assert!(matches!(
            Pages::list([4]).resolve(3, "a.pdf"),
            Err(PdfMergeError::PageOutOfRange {
                page: 4,
                total: 3,
                ..
            })
        ));
        assert!(matches!(
            Pages::list([0]).resolve(3, "a.pdf"),
            Err(PdfMergeError::PageOutOfRange { page: 0, .. })
        ));
        assert!(matches!(
            Pages::list([]).resolve(3, "a.pdf"),
            Err(PdfMergeError::EmptySelection { .. })
        ));
    }
}

// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Internal structured diagnostic carrier and compile-time `FeatureTag` projection seam.
//!
//! All option validation, structural limit checks, diagram front-ends, and
//! source-format transpilers emit [`Diag`] values carrying an optional
//! compile-time [`FeatureTag`] at the origin, eliminating English-message
//! substring matching while projecting cleanly onto `2.x` [`Error`],
//! [`ValidationIssue`], and [`DiagramIssue`] at public boundaries.

use std::cell::RefCell;

use super::diagram_lang::{DiagramIssue, DiagramSeverity};
use super::error::Error;
use super::error_codes::{ErrorCode, FeatureTag};
use super::schema::ValidationIssue;

thread_local! {
    static LAST_ORIGIN_DIAG: RefCell<Option<Diag>> = const { RefCell::new(None) };
}

/// Clears any stale origin diagnostic and tripped limit tag on the current thread.
pub(crate) fn clear_origin_diag() {
    LAST_ORIGIN_DIAG.with(|cell| {
        *cell.borrow_mut() = None;
    });
    super::limits::clear_tripped_feature();
}

/// Retags an active C4 origin diagnostic when invoked from PlantUML (`<C4/...>`).
#[cfg(all(feature = "plantuml", feature = "c4"))]
pub(crate) fn retag_origin_for_plantuml() {
    LAST_ORIGIN_DIAG.with(|cell| {
        if let Some(diag) = cell.borrow_mut().as_mut() {
            if matches!(diag.origin, DiagOrigin::Diagram("c4")) {
                diag.origin = DiagOrigin::Diagram("plantuml");
            }
            diag.feature = match diag.feature {
                Some(FeatureTag::C4UnsafeInclude) => Some(FeatureTag::PlantUmlUnsafeInclude),
                Some(FeatureTag::C4UnsupportedSyntax | FeatureTag::C4UnsupportedView) => {
                    if diag.code == ErrorCode::UnsupportedPreprocessor {
                        Some(FeatureTag::PlantUmlPreprocessorDefine)
                    } else {
                        Some(FeatureTag::PlantUmlUnsupportedSyntax)
                    }
                }
                other => other,
            };
        }
    });
}

/// Retags an active C4 origin diagnostic when invoked from Mermaid (`C4Context` etc.).
#[cfg(all(feature = "mermaid", feature = "c4"))]
pub(crate) fn retag_origin_for_mermaid() {
    LAST_ORIGIN_DIAG.with(|cell| {
        if let Some(diag) = cell.borrow_mut().as_mut()
            && matches!(diag.origin, DiagOrigin::Diagram("c4"))
        {
            diag.origin = DiagOrigin::MermaidLegacy;
            if matches!(
                diag.feature,
                Some(FeatureTag::C4UnsupportedSyntax | FeatureTag::C4UnsupportedView)
            ) {
                diag.feature = Some(FeatureTag::MermaidUnsupportedSyntax);
            }
        }
    });
}

/// Takes the origin [`Diag`] stashed for `err` when its message matches,
/// falling back to lossless conversion of public `Error` plus any tripped
/// [`FeatureTag`] recorded by `limits.rs`.
pub(crate) fn take_or_from_error(language: Option<&'static str>, err: Error) -> Diag {
    let stashed = LAST_ORIGIN_DIAG.with(|cell| cell.borrow_mut().take());
    if let Some(diag) = stashed
        && matches_public_error(&diag, &err)
    {
        return diag;
    }
    Diag::from_public_error(language, err, super::limits::take_tripped_feature())
}

fn matches_public_error(diag: &Diag, err: &Error) -> bool {
    match err {
        Error::Params { message } => diag.message == *message,
        Error::LimitExceeded { limit, message } => {
            diag.message == *message && matches!(diag.origin, DiagOrigin::Limit(l) if l == *limit)
        }
        Error::DarkThemeIncompatible { message } => diag.message == *message,
        #[cfg(feature = "mermaid")]
        Error::Mermaid { line, message } => diag.line == *line && diag.message == *message,
        #[cfg(feature = "dot")]
        Error::Dot { line, message } => diag.line == *line && diag.message == *message,
        Error::Diagram {
            line,
            code,
            message,
            ..
        } => diag.line == *line && diag.code.as_str() == *code && diag.message == *message,
        _ => false,
    }
}

/// Origin discriminator governing how [`Diag::into_error`] projects into `2.x` [`Error`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum DiagOrigin {
    /// Chart option validation or preflight envelope limits (`Error::Params`).
    Params,
    /// Core runtime structural or work limit (`Error::LimitExceeded`).
    Limit(&'static str),
    /// Diagram or source limit (`Error::Diagram` with `code: "limit_exceeded"`).
    DiagramLimit {
        language: &'static str,
        limit: &'static str,
    },
    /// Diagram language or source transpiler diagnostic (`Error::Diagram`).
    Diagram(&'static str),
    /// Legacy Mermaid entry-point diagnostic (`Error::Mermaid` on public Mermaid APIs;
    /// projects to `Error::Diagram` on `render_diagram*` and `ValidationIssue` / `DiagramIssue`).
    MermaidLegacy,
    /// Legacy Graphviz DOT entry-point diagnostic (`Error::Dot` on public DOT APIs;
    /// projects to `Error::Diagram` on `render_diagram*` and `ValidationIssue` / `DiagramIssue`).
    DotLegacy,
    /// Dual-pass adaptive `dark_theme` geometry/DOM incompatibility.
    DarkThemeIncompatible,
}

/// Crate-internal structured diagnostic value carried across validation, limits,
/// diagram front-ends, and source transpilers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Diag {
    pub(crate) severity: DiagramSeverity,
    pub(crate) origin: DiagOrigin,
    pub(crate) code: ErrorCode,
    pub(crate) feature: Option<FeatureTag>,
    pub(crate) path: String,
    pub(crate) line: Option<usize>,
    pub(crate) message: String,
    pub(crate) expected: Option<String>,
    pub(crate) suggestion: Option<String>,
}

pub(crate) type DiagResult<T> = std::result::Result<T, Box<Diag>>;

macro_rules! diag_code {
    (code: $lit:literal) => {
        const { ErrorCode::from_str_checked($lit) }
    };
}

#[allow(dead_code)]
impl Diag {
    pub(crate) fn params(
        code: ErrorCode,
        path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::Params,
            code,
            feature: None,
            path: path.into(),
            line: None,
            message: message.into(),
            expected: None,
            suggestion: None,
        }
    }

    pub(crate) fn params_msg(message: impl Into<String>) -> Self {
        Self::params(ErrorCode::Params, String::new(), message)
    }

    pub(crate) fn unknown_field(
        path: impl Into<String>,
        message: impl Into<String>,
        suggestion: Option<String>,
    ) -> Self {
        let code = diag_code!(code: "unknown_field");
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::Params,
            code,
            feature: None,
            path: path.into(),
            line: None,
            message: message.into(),
            expected: None,
            suggestion,
        }
    }

    pub(crate) fn envelope_limit(
        path: impl Into<String>,
        feature: FeatureTag,
        message: impl Into<String>,
        expected: impl Into<String>,
    ) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::Params,
            code: ErrorCode::LimitExceeded,
            feature: Some(feature),
            path: path.into(),
            line: None,
            message: message.into(),
            expected: Some(expected.into()),
            suggestion: None,
        }
    }

    pub(crate) fn runtime_limit(
        limit: &'static str,
        feature: FeatureTag,
        path: impl Into<String>,
        message: impl Into<String>,
        expected: Option<String>,
    ) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::Limit(limit),
            code: ErrorCode::LimitExceeded,
            feature: Some(feature),
            path: path.into(),
            line: None,
            message: message.into(),
            expected,
            suggestion: None,
        }
    }

    pub(crate) fn diagram(
        language: &'static str,
        code: ErrorCode,
        line: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::Diagram(language),
            code,
            feature: None,
            path: String::new(),
            line,
            message: message.into(),
            expected: None,
            suggestion: None,
        }
    }

    pub(crate) fn diagram_limit(
        language: &'static str,
        limit: &'static str,
        feature: FeatureTag,
        line: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::DiagramLimit { language, limit },
            code: ErrorCode::LimitExceeded,
            feature: Some(feature),
            path: String::new(),
            line,
            message: message.into(),
            expected: None,
            suggestion: None,
        }
    }

    pub(crate) fn mermaid(
        code: ErrorCode,
        line: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::MermaidLegacy,
            code,
            feature: None,
            path: String::new(),
            line,
            message: message.into(),
            expected: None,
            suggestion: None,
        }
    }

    pub(crate) fn dot(code: ErrorCode, line: Option<usize>, message: impl Into<String>) -> Self {
        Self {
            severity: DiagramSeverity::Error,
            origin: DiagOrigin::DotLegacy,
            code,
            feature: None,
            path: String::new(),
            line,
            message: message.into(),
            expected: None,
            suggestion: None,
        }
    }

    pub(crate) fn from_public_error(
        language: Option<&'static str>,
        err: Error,
        tripped_limit_feature: Option<FeatureTag>,
    ) -> Self {
        match err {
            Error::Params { message } => Self::params_msg(message),
            Error::DarkThemeIncompatible { message } => Self {
                severity: DiagramSeverity::Error,
                origin: DiagOrigin::DarkThemeIncompatible,
                code: ErrorCode::DarkThemeIncompatible,
                feature: None,
                path: String::new(),
                line: None,
                message,
                expected: None,
                suggestion: None,
            },
            Error::LimitExceeded { limit, message } => {
                let feature =
                    tripped_limit_feature.or_else(|| super::limits::limit_name_to_tag(limit));
                Self {
                    severity: DiagramSeverity::Error,
                    origin: match language {
                        Some(lang) => DiagOrigin::DiagramLimit {
                            language: lang,
                            limit,
                        },
                        None => DiagOrigin::Limit(limit),
                    },
                    code: ErrorCode::LimitExceeded,
                    feature,
                    path: String::new(),
                    line: None,
                    message,
                    expected: None,
                    suggestion: None,
                }
            }
            #[cfg(feature = "mermaid")]
            Error::Mermaid { line, message } => {
                Self::mermaid(ErrorCode::SyntaxError, line, message)
            }
            #[cfg(feature = "dot")]
            Error::Dot { line, message } => Self::dot(ErrorCode::SyntaxError, line, message),
            Error::Diagram {
                language,
                line,
                code,
                message,
                suggestion,
            } => {
                let parsed_code = ErrorCode::try_from_str(code).unwrap_or(ErrorCode::SyntaxError);
                let feature = if parsed_code == ErrorCode::LimitExceeded {
                    tripped_limit_feature
                } else {
                    None
                };
                Self {
                    severity: DiagramSeverity::Error,
                    origin: DiagOrigin::Diagram(language),
                    code: parsed_code,
                    feature,
                    path: String::new(),
                    line,
                    message,
                    expected: None,
                    suggestion,
                }
            }
            other => {
                let parsed_code =
                    ErrorCode::try_from_str(other.code()).unwrap_or(ErrorCode::Params);
                match language {
                    Some(lang) => Self {
                        severity: DiagramSeverity::Error,
                        origin: DiagOrigin::Diagram(lang),
                        code: parsed_code,
                        feature: None,
                        path: String::new(),
                        line: None,
                        message: other.to_string(),
                        expected: None,
                        suggestion: None,
                    },
                    None => Self {
                        severity: DiagramSeverity::Error,
                        origin: DiagOrigin::Params,
                        code: parsed_code,
                        feature: None,
                        path: String::new(),
                        line: None,
                        message: other.to_string(),
                        expected: None,
                        suggestion: None,
                    },
                }
            }
        }
    }

    pub(crate) fn with_feature(mut self, feature: FeatureTag) -> Self {
        self.feature = Some(feature);
        self
    }

    pub(crate) fn with_maybe_feature(mut self, feature: Option<FeatureTag>) -> Self {
        self.feature = feature;
        self
    }

    pub(crate) fn with_severity(mut self, severity: DiagramSeverity) -> Self {
        self.severity = severity;
        self
    }

    pub(crate) fn with_path(mut self, path: impl Into<String>) -> Self {
        self.path = path.into();
        self
    }

    pub(crate) fn with_line(mut self, line: Option<usize>) -> Self {
        self.line = line;
        self
    }

    pub(crate) fn with_expected(mut self, expected: impl Into<String>) -> Self {
        self.expected = Some(expected.into());
        self
    }

    pub(crate) fn with_maybe_expected(mut self, expected: Option<String>) -> Self {
        self.expected = expected;
        self
    }

    pub(crate) fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(suggestion.into());
        self
    }

    pub(crate) fn with_maybe_suggestion(mut self, suggestion: Option<String>) -> Self {
        self.suggestion = suggestion;
        self
    }

    /// Losslessly projects to a JSON validation issue without inspecting English text.
    pub(crate) fn into_validation_issue(self) -> ValidationIssue {
        ValidationIssue {
            code: self.code.as_str(),
            path: self.path,
            message: self.message,
            expected: self.expected,
            suggestion: self.suggestion,
            line: self.line,
            feature: self.feature.map(FeatureTag::as_str),
        }
    }

    /// Losslessly projects to a diagram validation issue without inspecting English text.
    pub(crate) fn into_diagram_issue(self) -> DiagramIssue {
        DiagramIssue {
            severity: self.severity,
            code: self.code.as_str(),
            line: self.line,
            message: self.message,
            suggestion: self.suggestion,
            feature: self.feature.map(FeatureTag::as_str),
        }
    }

    /// Stashes `self` on the current thread so callers propagating `Result<_, Error>`
    /// recover the full `ErrorCode`, [`FeatureTag`], and suggestion at the seam.
    pub(crate) fn into_tagged_error(self) -> Error {
        let copy = self.clone();
        LAST_ORIGIN_DIAG.with(|cell| {
            *cell.borrow_mut() = Some(copy);
        });
        self.into_error()
    }

    /// Projects to the `2.x` public [`Error`] preserving legacy `Error::Mermaid`,
    /// `Error::Dot`, `Error::LimitExceeded`, and `Error::Params` variants.
    pub(crate) fn into_error(self) -> Error {
        match self.origin {
            DiagOrigin::Params => Error::Params {
                message: self.message,
            },
            DiagOrigin::Limit(limit) => Error::LimitExceeded {
                limit,
                message: self.message,
            },
            DiagOrigin::DarkThemeIncompatible => Error::DarkThemeIncompatible {
                message: self.message,
            },
            #[cfg(feature = "mermaid")]
            DiagOrigin::MermaidLegacy => Error::Mermaid {
                line: self.line,
                message: self.message,
            },
            #[cfg(not(feature = "mermaid"))]
            DiagOrigin::MermaidLegacy => Error::Diagram {
                language: "mermaid",
                line: self.line,
                code: self.code.as_str(),
                message: self.message,
                suggestion: self.suggestion,
            },
            #[cfg(feature = "dot")]
            DiagOrigin::DotLegacy => Error::Dot {
                line: self.line,
                message: self.message,
            },
            #[cfg(not(feature = "dot"))]
            DiagOrigin::DotLegacy => Error::Diagram {
                language: "dot",
                line: self.line,
                code: self.code.as_str(),
                message: self.message,
                suggestion: self.suggestion,
            },
            DiagOrigin::Diagram(language) | DiagOrigin::DiagramLimit { language, .. } => {
                Error::Diagram {
                    language,
                    line: self.line,
                    code: self.code.as_str(),
                    message: self.message,
                    suggestion: self.suggestion,
                }
            }
        }
    }

    /// Projects to unified [`Error::Diagram`] for `render_diagram*` (except
    /// [`Error::DarkThemeIncompatible`]).
    #[cfg_attr(
        not(any(
            feature = "mermaid",
            feature = "dot",
            feature = "dbml",
            feature = "wavedrom",
            feature = "svgbob",
            feature = "plantuml",
            feature = "c4",
            feature = "d2"
        )),
        allow(dead_code)
    )]
    pub(crate) fn into_diagram_surface_error(self, language: &'static str) -> Error {
        match self.origin {
            DiagOrigin::DarkThemeIncompatible => Error::DarkThemeIncompatible {
                message: self.message,
            },
            DiagOrigin::Diagram(lang) => Error::Diagram {
                language: lang,
                line: self.line,
                code: self.code.as_str(),
                message: self.message,
                suggestion: self.suggestion,
            },
            _ => Error::Diagram {
                language,
                line: self.line,
                code: self.code.as_str(),
                message: self.message,
                suggestion: self.suggestion,
            },
        }
    }
}

impl From<Diag> for Error {
    fn from(diag: Diag) -> Self {
        diag.into_error()
    }
}

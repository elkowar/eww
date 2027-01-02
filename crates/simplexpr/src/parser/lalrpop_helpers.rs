use eww_shared_util::Span;

use crate::SimplExpr;

use super::lexer::{LexicalError, Sp, StrLitSegment, Token};

pub fn b<T>(x: T) -> Box<T> {
    Box::new(x)
}

fn parse_interpolation(
    parser: &crate::simplexpr_parser::ExprParser,
    file_id: usize,
    toks: Vec<Sp<Token>>,
    span: Span,
) -> Result<SimplExpr, lalrpop_util::ParseError<usize, Token, LexicalError>> {
    if toks.is_empty() {
        return Err(lalrpop_util::ParseError::User {
            error: LexicalError::with_message(
                Span(span.0.saturating_sub(2), span.1.saturating_add(1), file_id),
                "Expected an expression inside string interpolation",
            ),
        });
    }
    parser.parse(file_id, toks.into_iter().map(Ok))
}

pub fn parse_stringlit(
    span: Span,
    mut segs: Vec<Sp<StrLitSegment>>,
) -> Result<SimplExpr, lalrpop_util::ParseError<usize, Token, LexicalError>> {
    let file_id = span.2;
    let parser = crate::simplexpr_parser::ExprParser::new();

    if segs.len() == 1 {
        let (lo, seg, hi) = segs.remove(0);
        let span = Span(lo, hi, file_id);
        match seg {
            StrLitSegment::Literal(lit) => Ok(SimplExpr::literal(span, lit)),
            StrLitSegment::Interp(toks) => parse_interpolation(&parser, file_id, toks, span),
        }
    } else {
        let elems = segs
            .into_iter()
            .filter_map(|(lo, segment, hi)| {
                let span = Span(lo, hi, file_id);
                match segment {
                    StrLitSegment::Literal(lit) if lit.is_empty() => None,
                    StrLitSegment::Literal(lit) => Some(Ok(SimplExpr::literal(span, lit))),
                    StrLitSegment::Interp(toks) => Some(parse_interpolation(&parser, file_id, toks, span)),
                }
            })
            .collect::<Result<Vec<SimplExpr>, _>>()?;
        Ok(SimplExpr::Concat(span, elems))
    }
}

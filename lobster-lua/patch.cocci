@@
expression msg, posi;
@@
- ParserError { message: msg, pos: posi }
+ ParserError::new(msg, posi)

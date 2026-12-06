//! The input suite: typing into a field and telling the user what is wrong
//! with it.
//!
//! Two files, one topic — `text_input` pins focus scopes, editing state and IME
//! composition; `validation` pins field errors. They are grouped because they
//! are the same widget family, not to keep a directory count down.

mod text_input;
mod validation;

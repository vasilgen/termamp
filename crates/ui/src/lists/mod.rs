//! The lists: the Finder columns (the Library, then what each opens), and the boxes
//! beside and under them (the playlist, Recent, the songs played, More like this).
//! What each list holds is in [`browse`]; the lists' state and moving around them in
//! [`state`]; the playlist, the liked songs and sorting in [`library`]; their drawing in
//! [`view`].

pub(crate) mod browse;
pub(crate) mod library;
pub(crate) mod state;
pub(crate) mod view;

pub type Row = ((&'static str, &'static str), &'static [&'static str]);

include!(concat!(env!("OUT_DIR"), "/tables.rs"));

#![no_std]
#![no_main]
#![forbid(unsafe_code)]
mod policy;
ckb_std::entry!(program_entry);
ckb_std::default_alloc!();

fn program_entry() -> i8 {
    morph_script_common::rna::runtime::channel::apply::<policy::Rules<0>>()
        .map_or_else(|error| error as i8, |()| 0)
}

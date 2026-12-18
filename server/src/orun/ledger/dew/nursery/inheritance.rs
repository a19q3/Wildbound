use common::uuid::Uuid;
use common_net::msg::orun::nursery::{Birth, Egg, Look};
use sha2::{Digest, Sha256};

// Version 1 crosses the two true-breeding pilot populations. Their fixed
// rhythm alleles yield night-active young. Each parent also passes one of
// its two marking alleles. Training, habitat and work counters start empty.
pub(super) fn inherit(egg: Egg, owner: Uuid, seed: Uuid) -> Result<Birth, &'static str> {
    if egg.rules != 1 {
        return Err("unsupported inheritance rules");
    }
    let mut h = Sha256::new();
    h.update(b"orun.dewgullet.birth.v1");
    h.update(seed.as_bytes());
    for parent in egg.parents {
        h.update(parent.as_bytes());
    }
    let bytes = h.finalize();
    let rhythm = [
        egg.rhythms[0][(bytes[0] & 1) as usize],
        egg.rhythms[1][(bytes[1] & 1) as usize],
    ];
    let markings = [(bytes[0] >> 1) & 1, (bytes[1] >> 1) & 1];
    let look = Look::resolve(2 + (markings[0] ^ markings[1]));
    let id = Uuid::from_bytes(bytes[2..18].try_into().unwrap());
    Ok(Birth {
        egg,
        id,
        owner,
        rhythm,
        markings,
        look,
    })
}

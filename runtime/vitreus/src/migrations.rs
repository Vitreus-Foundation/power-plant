use super::*;

pub type Permanent = (
    pallet_xcm::migration::MigrateToLatestXcmVersion<Runtime>,
    pallet_energy_generation::migrations::FixCooperatorStake<Runtime>,
);

pub type Unreleased = (
    pallet_energy_generation::migrations::v17::MigrateStakeToHold<Runtime, Balances>,
    // The disabled validators get the highest offence severity, as `disable_index` gives them.
    pallet_session::migrations::v1::MigrateV0ToV1<
        Runtime,
        pallet_session::migrations::v1::InitOffenceSeverity<Runtime>,
    >,
);

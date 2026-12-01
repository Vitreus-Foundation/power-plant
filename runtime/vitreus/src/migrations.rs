use super::*;

pub type Permanent = (
    pallet_xcm::migration::MigrateToLatestXcmVersion<Runtime>,
    pallet_energy_generation::migrations::FixCooperatorStake<Runtime>,
);

pub type Unreleased =
    (pallet_energy_generation::migrations::v17::MigrateStakeToHold<Runtime, Balances>,);

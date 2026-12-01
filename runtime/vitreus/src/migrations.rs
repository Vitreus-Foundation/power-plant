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
    parachains_scheduler::migration::MigrateV2ToV3<Runtime>,
    parachains_shared::migration::MigrateToV1<Runtime>,
    VitreusDexV7,
);

#[cfg(feature = "mainnet-runtime")]
pub type VitreusDexV7 = ();
#[cfg(feature = "testnet-runtime")]
pub type VitreusDexV7 = (
    pallet_vitreus_dex::migrations::v7::MigrateToV7<Runtime>,
    pallet_vitreus_dex::migrations::EndowFeeEscrow<Runtime, xcm_config::TreasuryAccount>,
);

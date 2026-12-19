use super::*;
use pallet_balances::WeightInfo as _;

pub type Permanent = (
    pallet_xcm::migration::MigrateToLatestXcmVersion<Runtime>,
    pallet_energy_generation::migrations::FixCooperatorStake<Runtime>,
);

pub type V0217 = (
    pallet_treasury::migration::cleanup_proposals::Migration<Runtime, (), BalanceUnreserveWeight>,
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

pub type Unreleased = ();

parameter_types! {
    pub BalanceUnreserveWeight: Weight =
        <Runtime as pallet_balances::Config>::WeightInfo::force_unreserve();
}

#[cfg(feature = "mainnet-runtime")]
pub type VitreusDexV7 = ();
#[cfg(feature = "testnet-runtime")]
pub type VitreusDexV7 = (
    pallet_vitreus_dex::migrations::v7::MigrateToV7<Runtime>,
    pallet_vitreus_dex::migrations::EndowFeeEscrow<Runtime, xcm_config::TreasuryAccount>,
);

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
    V0217Launchpad,
);

pub type Unreleased = (
    frame_support::migrations::RemoveStorage<
        EnergyGenerationPalletName,
        CanceledSlashPayoutStorageName,
        RuntimeDbWeight,
    >,
    frame_support::migrations::RemovePallet<HotfixSufficientsPalletName, RuntimeDbWeight>,
    assets_evm_revert_code::WriteAssetsEvmRevertCode,
);

parameter_types! {
    pub BalanceUnreserveWeight: Weight =
        <Runtime as pallet_balances::Config>::WeightInfo::force_unreserve();
    pub EnergyGenerationPalletName: &'static str =
        <EnergyGeneration as frame_support::traits::PalletInfoAccess>::name();
    pub const CanceledSlashPayoutStorageName: &'static str = "CanceledSlashPayout";
    pub const HotfixSufficientsPalletName: &'static str = "HotfixSufficients";
}

#[cfg(feature = "mainnet-runtime")]
pub type V0217Launchpad = ();
#[cfg(feature = "testnet-runtime")]
pub type V0217Launchpad = (
    pallet_vitreus_dex::migrations::v7::MigrateToV7<Runtime>,
    pallet_vitreus_dex::migrations::EndowFeeEscrow<Runtime, xcm_config::TreasuryAccount>,
    launchpad_asset_cursor::ResetLaunchpadAssetCursor,
);

#[cfg(feature = "testnet-runtime")]
mod launchpad_asset_cursor {
    use super::*;
    use crate::launchpad::LaunchpadReservedAssets;
    use frame_support::traits::{Contains, OnRuntimeUpgrade};

    fn in_launch_range(id: AssetId) -> bool {
        LaunchpadReservedAssets::contains(&NativeOrAssetId::WithId(id))
    }

    /// Removes the launchpad's asset id cursor if it lies outside the launch token range, so the
    /// next launch takes its id from `LaunchAssetBase + NextLaunchId` again.
    pub struct ResetLaunchpadAssetCursor;
    impl OnRuntimeUpgrade for ResetLaunchpadAssetCursor {
        fn on_runtime_upgrade() -> Weight {
            let db = <Runtime as frame_system::Config>::DbWeight::get();
            match pallet_launchpad::NextAssetId::<Runtime>::get() {
                Some(cursor) if !in_launch_range(cursor) => {
                    pallet_launchpad::NextAssetId::<Runtime>::kill();
                    log::info!("Removed the launchpad asset id cursor {cursor}");
                    db.reads_writes(1, 1)
                },
                _ => db.reads(1),
            }
        }

        #[cfg(feature = "try-runtime")]
        fn post_upgrade(_state: Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
            frame_support::ensure!(
                pallet_launchpad::NextAssetId::<Runtime>::get().is_none_or(in_launch_range),
                "The launchpad asset id cursor lies outside the launch token range"
            );
            Ok(())
        }
    }
}

mod assets_evm_revert_code {
    use super::*;
    use crate::evm::precompiles::assets::{asset_precompile_address, REVERT_CODE};
    use frame_support::traits::{Defensive, OnRuntimeUpgrade};
    use pallet_evm::AccountCodes;

    /// Gives the assets that existed before [`EvmRevertCode`] the revert code it writes at a new
    /// asset's ERC-20 precompile address.
    ///
    /// [`EvmRevertCode`]: crate::evm::precompiles::assets::EvmRevertCode
    pub struct WriteAssetsEvmRevertCode;
    impl OnRuntimeUpgrade for WriteAssetsEvmRevertCode {
        fn on_runtime_upgrade() -> Weight {
            let db = <Runtime as frame_system::Config>::DbWeight::get();
            let mut weight = Weight::zero();

            for id in pallet_assets::Asset::<Runtime>::iter_keys() {
                weight.saturating_accrue(db.reads(1));
                let Some(address) = asset_precompile_address(id) else {
                    continue;
                };

                weight.saturating_accrue(db.reads(1));
                let code = AccountCodes::<Runtime>::get(address);
                if code.is_empty() {
                    let _ = EVM::create_account(address, REVERT_CODE.to_vec(), None)
                        .defensive_proof("Writing code with no caller can't fail");
                    // `create_account` takes 2 reads and 3 writes. If it creates the account,
                    // `NacManaging` mints a NAC NFT for it with up to 8 reads and 8 writes more.
                    weight.saturating_accrue(db.reads_writes(2 + 8, 3 + 8));
                    log::info!("Wrote the revert code at the ERC-20 precompile of asset {id}");
                } else if code != REVERT_CODE {
                    log::error!(
                        "The ERC-20 precompile address of asset {id} holds code other than the \
                         revert code"
                    );
                }
            }

            weight
        }

        #[cfg(feature = "try-runtime")]
        fn post_upgrade(_state: Vec<u8>) -> Result<(), sp_runtime::TryRuntimeError> {
            for id in pallet_assets::Asset::<Runtime>::iter_keys() {
                if let Some(address) = asset_precompile_address(id) {
                    frame_support::ensure!(
                        AccountCodes::<Runtime>::get(address) == REVERT_CODE,
                        "An asset's ERC-20 precompile address holds no revert code"
                    );
                }
            }
            Ok(())
        }
    }
}

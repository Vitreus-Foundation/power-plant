use std::marker::PhantomData;

use parity_scale_codec::{Decode, Encode};
use sc_client_api::{Backend, StorageKey, StorageProvider};
use sp_core::{H160, H256, U256};
use sp_runtime::traits::{HashingFor, UniqueSaturatedInto};
use sp_state_machine::OverlayedChanges;
use vitreus_power_plant_runtime::{opaque::Block, AccountId, Balance, Nonce, Runtime, VNRG};

type AccountInfo = frame_system::AccountInfo<Nonce, <Runtime as frame_system::Config>::AccountData>;
type AssetAccount = pallet_assets::AssetAccountOf<Runtime, ()>;
type AssetDetails =
    pallet_assets::AssetDetails<Balance, AccountId, pallet_assets::DepositBalanceOf<Runtime>>;

/// Writes the balance of an `eth_call` state override to the account's VNRG and its nonce to
/// `frame_system`, skipping accounts that have no entry there.
pub struct EvmAccountStorageOverride<C, BE>(PhantomData<(C, BE)>);

impl<C, BE> fp_rpc::RuntimeStorageOverride<Block, C> for EvmAccountStorageOverride<C, BE>
where
    C: StorageProvider<Block, BE> + Send + Sync,
    BE: Backend<Block>,
{
    fn is_enabled() -> bool {
        true
    }

    fn set_overlayed_changes(
        client: &C,
        overlayed_changes: &mut OverlayedChanges<HashingFor<Block>>,
        block: H256,
        _version: u32,
        address: H160,
        balance: Option<U256>,
        nonce: Option<U256>,
    ) {
        let account = AccountId::from(address);

        if let Some(nonce) = nonce {
            let key = frame_system::Account::<Runtime>::hashed_key_for(account);
            if let Some(mut info) =
                read::<AccountInfo, _, _>(client, overlayed_changes, block, &key)
            {
                info.nonce = nonce.unique_saturated_into();
                overlayed_changes.set_storage(key, Some(info.encode()));
            }
        }

        if let Some(balance) = balance {
            let account_key =
                pallet_assets::Account::<Runtime>::hashed_key_for(VNRG::get(), account);
            let asset_key = pallet_assets::Asset::<Runtime>::hashed_key_for(VNRG::get());

            if let (Some(mut asset_account), Some(mut asset)) = (
                read::<AssetAccount, _, _>(client, overlayed_changes, block, &account_key),
                read::<AssetDetails, _, _>(client, overlayed_changes, block, &asset_key),
            ) {
                let requested: Balance = balance.unique_saturated_into();
                // The EVM sees the balance less the minimum balance, which `Preserve` keeps.
                let balance = requested.saturating_add(asset.min_balance);
                // `pallet_assets` caps the spendable balance at the supply.
                let others_supply = asset.supply.saturating_sub(asset_account.balance);

                asset_account.balance = balance;
                overlayed_changes.set_storage(account_key, Some(asset_account.encode()));

                asset.supply = others_supply.saturating_add(balance);
                overlayed_changes.set_storage(asset_key, Some(asset.encode()));
            }
        }
    }

    fn into_account_id_bytes(address: H160) -> Vec<u8> {
        AccountId::from(address).encode()
    }
}

/// Reads `key` from the overlay first, because Frontier applies the overrides of all accounts to
/// one overlay. Returns `None` also when the state can't be read or decoded.
fn read<V: Decode, C, BE>(
    client: &C,
    overlay: &mut OverlayedChanges<HashingFor<Block>>,
    block: H256,
    key: &[u8],
) -> Option<V>
where
    C: StorageProvider<Block, BE>,
    BE: Backend<Block>,
{
    let data = match overlay.storage(key) {
        Some(value) => value?.to_vec(),
        None => client.storage(block, &StorageKey(key.to_vec())).ok()??.0,
    };
    V::decode(&mut &data[..]).ok()
}

use crate::{
    opaque, Babe, Balances, EnergyFee, NacManaging, Runtime, RuntimeCall, RuntimeOrigin,
    UncheckedExtrinsic,
};
use core::marker::PhantomData;
use ethereum::AuthorizationList;
use frame_support::{
    traits::{
        fungible::Inspect as _,
        tokens::{Fortitude, Preservation},
        FindAuthor,
    },
    weights::Weight,
};
use pallet_energy_fee::{CallFee, CustomFee};
use pallet_ethereum::{Transaction, TransactionAction, TransactionData};
use pallet_evm::{AddressMapping, EnsureCreateOrigin, Error, FeeCalculator};
use parity_scale_codec::{Decode, Encode};
use sp_core::{crypto::ByteArray, H160, H256, U256};
use sp_runtime::{
    traits::{DispatchInfoOf, Dispatchable, PostDispatchInfoOf},
    transaction_validity::{InvalidTransaction, TransactionValidity, TransactionValidityError},
    ConsensusEngineId,
};
use sp_std::vec::Vec;

pub struct FixedFeeCalculator;
impl FeeCalculator for FixedFeeCalculator {
    fn min_gas_price() -> (U256, Weight) {
        (U256::one(), Weight::zero())
    }
}

pub struct FindAuthorTruncated<F>(PhantomData<F>);
impl<F: FindAuthor<u32>> FindAuthor<H160> for FindAuthorTruncated<F> {
    fn find_author<'a, I>(digests: I) -> Option<H160>
    where
        I: 'a + IntoIterator<Item = (ConsensusEngineId, &'a [u8])>,
    {
        if let Some(author_index) = F::find_author(digests) {
            let (public, _) = Babe::authorities()[author_index as usize].clone();
            return Some(H160::from_slice(&public.to_raw_vec()[4..24]));
        }
        None
    }
}

/// Returns the weight limit and the base proof size of a call or a contract creation that the
/// runtime API runs, as `pallet-ethereum` counts them for a transaction in a block.
pub fn estimated_transaction_weight(
    action: TransactionAction,
    input: Vec<u8>,
    gas_limit: u64,
    access_list: Vec<(H160, Vec<H256>)>,
    authorization_list: AuthorizationList,
) -> (Option<Weight>, Option<u64>) {
    // The type of the transaction that will be sent is unknown here. An EIP-1559 transaction has
    // two fee fields where a legacy one has only the gas price, so it is longer, and an estimate
    // for it is enough for both. The zeros stand for fields whose encoded length doesn't depend on
    // the value.
    pallet_ethereum::Pallet::<Runtime>::transaction_weight(&TransactionData {
        action,
        input,
        nonce: U256::zero(),
        gas_limit: gas_limit.into(),
        gas_price: None,
        max_fee_per_gas: Some(U256::zero()),
        max_priority_fee_per_gas: Some(U256::zero()),
        value: U256::zero(),
        chain_id: Some(0),
        access_list,
        authorization_list,
    })
}

#[derive(Clone)]
pub struct TransactionConverter;

impl fp_rpc::ConvertTransaction<UncheckedExtrinsic> for TransactionConverter {
    fn convert_transaction(&self, transaction: pallet_ethereum::Transaction) -> UncheckedExtrinsic {
        UncheckedExtrinsic::new_bare(
            pallet_ethereum::Call::<Runtime>::transact { transaction }.into(),
        )
    }
}

impl fp_rpc::ConvertTransaction<opaque::UncheckedExtrinsic> for TransactionConverter {
    fn convert_transaction(
        &self,
        transaction: pallet_ethereum::Transaction,
    ) -> opaque::UncheckedExtrinsic {
        let extrinsic = UncheckedExtrinsic::new_bare(
            pallet_ethereum::Call::<Runtime>::transact { transaction }.into(),
        );
        let encoded = extrinsic.encode();
        opaque::UncheckedExtrinsic::decode(&mut &encoded[..])
            .expect("Encoded extrinsic is always valid")
    }
}

// NAC level required for an Ethereum transaction.
const CALL_ACCESS_LEVEL: u8 = 1;

// user doesn't have NAC to dispatch transaction
const ACCESS_RESTRICTED: u8 = u8::MAX;

// The sender can't create contracts.
const CREATION_RESTRICTED: u8 = u8::MAX - 1;

/// Runs the runtime's own checks of an Ethereum transaction from `sender`, which `pallet-ethereum`
/// doesn't do.
fn validate_ethereum_call(
    call: &RuntimeCall,
    sender: &H160,
    dispatch_info: &DispatchInfoOf<RuntimeCall>,
) -> Result<(), TransactionValidityError> {
    if let RuntimeCall::Ethereum(pallet_ethereum::Call::transact { transaction }) = call {
        let action = match transaction {
            Transaction::Legacy(transaction) => transaction.action,
            Transaction::EIP2930(transaction) => transaction.action,
            Transaction::EIP1559(transaction) => transaction.action,
            // The EVM runs Cancun, which has no EIP-7702, so the authorizations of such a
            // transaction would be ignored.
            Transaction::EIP7702(_) => return Err(InvalidTransaction::Call.into()),
        };

        // The EVM applies `CreateOriginFilter` only when it runs the transaction, and a rejected
        // sender pays no fee. Checking it here keeps such transactions out of blocks.
        if action == TransactionAction::Create {
            <Runtime as pallet_evm::Config>::CreateOriginFilter::check_create_origin(sender)
                .map_err(|_: Error<Runtime>| InvalidTransaction::Custom(CREATION_RESTRICTED))?;
        }
    }

    let account_id = <Runtime as pallet_evm::Config>::AddressMapping::into_account_id(*sender);

    if let CallFee::EVM(amount) = EnergyFee::dispatch_info_to_fee(call, Some(dispatch_info), None) {
        let (_, fee_vtrs_amount) = EnergyFee::calculate_fee_parts(&account_id, amount)
            .ok_or(InvalidTransaction::Payment)?;

        let vtrs_balance =
            Balances::reducible_balance(&account_id, Preservation::Protect, Fortitude::Polite);

        if fee_vtrs_amount > vtrs_balance {
            return Err(InvalidTransaction::Payment.into());
        }
    }

    if !NacManaging::user_has_access(account_id, CALL_ACCESS_LEVEL) {
        return Err(InvalidTransaction::Custom(ACCESS_RESTRICTED).into());
    }

    Ok(())
}

impl fp_self_contained::SelfContainedCall for RuntimeCall {
    type SignedInfo = H160;

    fn is_self_contained(&self) -> bool {
        match self {
            RuntimeCall::Ethereum(call) => call.is_self_contained(),
            _ => false,
        }
    }

    fn check_self_contained(&self) -> Option<Result<Self::SignedInfo, TransactionValidityError>> {
        match self {
            RuntimeCall::Ethereum(call) => call.check_self_contained(),
            _ => None,
        }
    }

    fn validate_self_contained(
        &self,
        info: &Self::SignedInfo,
        dispatch_info: &DispatchInfoOf<RuntimeCall>,
        len: usize,
    ) -> Option<TransactionValidity> {
        match self {
            RuntimeCall::Ethereum(call) => {
                if let Err(error) = validate_ethereum_call(self, info, dispatch_info) {
                    return Some(Err(error));
                }

                call.validate_self_contained(info, dispatch_info, len)
            },
            _ => None,
        }
    }

    // The default implementation calls `validate_self_contained`, which accepts nonces above the
    // sender's current one and doesn't count the transaction towards the block's weight and length.
    fn pre_dispatch_self_contained(
        &self,
        info: &Self::SignedInfo,
        dispatch_info: &DispatchInfoOf<RuntimeCall>,
        len: usize,
    ) -> Option<Result<(), TransactionValidityError>> {
        match self {
            RuntimeCall::Ethereum(call) => {
                if let Err(error) = validate_ethereum_call(self, info, dispatch_info) {
                    return Some(Err(error));
                }

                call.pre_dispatch_self_contained(info, dispatch_info, len)
            },
            _ => None,
        }
    }

    fn apply_self_contained(
        self,
        info: Self::SignedInfo,
    ) -> Option<sp_runtime::DispatchResultWithInfo<PostDispatchInfoOf<Self>>> {
        match self {
            call @ RuntimeCall::Ethereum(pallet_ethereum::Call::transact { .. }) => {
                Some(call.dispatch(RuntimeOrigin::from(
                    pallet_ethereum::RawOrigin::EthereumTransaction(info),
                )))
            },
            _ => None,
        }
    }
}

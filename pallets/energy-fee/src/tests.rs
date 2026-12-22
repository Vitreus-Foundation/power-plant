//! Tests for the module.

use crate::{mock::*, BurnedEnergy, BurnedEnergyThreshold, CheckEnergyFee, Event};
use frame_support::{
    dispatch::{DispatchInfo, GetDispatchInfo, Pays, PostDispatchInfo},
    traits::{
        fungible::{Inspect, Mutate},
        Hooks,
    },
};
use frame_system::{
    mocking::MockUncheckedExtrinsic,
    weights::{SubstrateWeight as SystemWeight, WeightInfo as _},
    RawOrigin,
};
use pallet_assets::{weights::SubstrateWeight as AssetsWeight, WeightInfo as _};
use pallet_evm::OnChargeEVMTransaction;
use pallet_transaction_payment::{ChargeTransactionPayment, Multiplier, OnChargeTransaction};
use parity_scale_codec::Encode;
use sp_arithmetic::Perbill;
use sp_core::U256;
#[allow(deprecated)]
use sp_runtime::traits::SignedExtension;
use sp_runtime::{
    traits::{DispatchTransaction, Dispatchable, One},
    transaction_validity::{InvalidTransaction, TransactionSource, TransactionValidityError},
    DispatchError, FixedPointNumber, Perquintill,
};

type Extrinsic = MockUncheckedExtrinsic<Test>;

const INITIAL_ENERGY_BALANCE: Balance = 1_000_000_000_000;

// TODO: replace numeric constants with named constants and define all of them in mock

#[test]
fn withdraw_fee_with_stock_coefficients_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);

        let system_remark_call: RuntimeCall =
            RuntimeCall::System(frame_system::Call::remark { remark: [1u8; 32].to_vec() });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: SystemWeight::<Test>::remark(32), ..Default::default() };

        let extrinsic_len: u32 =
            Extrinsic::new_signed(system_remark_call.clone(), ALICE, (), ()).encode().len() as u32;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &system_remark_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");
        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &From::from(()),
            0,
            0,
            withdraw_result
        )
        .is_ok());

        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance.saturating_sub(computed_fee),
        );
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(computed_fee)
        );

        System::assert_has_event(
            Event::<Test>::EnergyFeePaid { who: ALICE, amount: computed_fee }.into(),
        );
    });
}

#[test]
fn withdraw_fee_with_custom_coefficients_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_fee_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        );
        assert!(withdraw_fee_result.is_ok());

        let post_dispatch_info: PostDispatchInfo = PostDispatchInfo {
            actual_weight: Some(AssetsWeight::<Test>::transfer()),
            ..Default::default()
        };

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &post_dispatch_info,
            computed_fee,
            0,
            withdraw_fee_result.unwrap()
        )
        .is_ok());

        let constant_fee = GetConstantEnergyFee::get();

        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance.saturating_sub(constant_fee),
        );

        assert_eq!(
            BurnedEnergy::<Test>::get(),
            Perbill::from_rational(8u32, 10u32).mul_floor(constant_fee)
        );

        System::assert_has_event(
            Event::<Test>::EnergyFeePaid { who: ALICE, amount: constant_fee }.into(),
        );
    });
}

#[test]
fn pays_no_refunds_fee() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance - GetConstantEnergyFee::get(),
        );

        let post_dispatch_info: PostDispatchInfo =
            PostDispatchInfo { actual_weight: None, pays_fee: Pays::No };

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &post_dispatch_info,
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance);
        assert_eq!(BalancesVNRG::balance(&FEE_DEST), 0);
        assert_eq!(BurnedEnergy::<Test>::get(), 0);
        assert_eq!(ReportedEnergyBurn::get(), 0);
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: 0 }.into());
    });
}

#[test]
fn pays_no_refunds_exchanged_fee_in_vnrg() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee / 4).execute_with(|| {
        System::set_block_number(1);
        // VNRG, SNRG and LNRG cover a quarter of the fee each, VTRS buys the last quarter.
        StaticEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint SNRG");
        LiquidEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint LNRG");
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        let post_dispatch_info: PostDispatchInfo =
            PostDispatchInfo { actual_weight: None, pays_fee: Pays::No };

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &post_dispatch_info,
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        let vtrs_fee = VNRG_TO_VTRS_RATE
            .checked_mul_int(fee / 4)
            .expect("Expected to calculate missing fee in VTRS");

        assert_eq!(BalancesVNRG::balance(&ALICE), fee);
        assert_eq!(StaticEnergyAsset::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::total_issuance(), 0);
        assert_eq!(LiquidEnergyAsset::balance(&ALICE), 0);
        assert_eq!(LiquidEnergyAsset::total_issuance(), 0);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance - vtrs_fee);
        assert_eq!(BalancesVNRG::balance(&FEE_DEST), 0);
        assert_eq!(BurnedEnergy::<Test>::get(), 0);
        assert_eq!(ReportedEnergyBurn::get(), 0);
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: 0 }.into());
    });
}

#[test]
fn zero_fee_withdraws_nothing() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);

        let system_remark_call: RuntimeCall =
            RuntimeCall::System(frame_system::Call::remark { remark: [1u8; 32].to_vec() });

        let dispatch_info: DispatchInfo = DispatchInfo {
            call_weight: SystemWeight::<Test>::remark(32),
            pays_fee: Pays::No,
            ..Default::default()
        };

        let extrinsic_len: u32 =
            Extrinsic::new_signed(system_remark_call.clone(), ALICE, (), ()).encode().len() as u32;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);
        assert_eq!(computed_fee, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &system_remark_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");
        assert!(withdraw_result.is_none());

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &PostDispatchInfo::default(),
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance);
        assert_eq!(BalancesVNRG::balance(&FEE_DEST), 0);
        assert_eq!(BurnedEnergy::<Test>::get(), 0);
        assert_eq!(ReportedEnergyBurn::get(), 0);
        assert!(FeeWithdrawals::get().is_empty());
        assert!(System::events().is_empty());
    });
}

#[test]
fn zero_fee_check_needs_no_funds() {
    new_test_ext(0).execute_with(|| {
        // The call would be charged the flat fee, so only its zero computed fee lets the check pass.
        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: 1,
            });

        let dispatch_info: DispatchInfo = DispatchInfo {
            call_weight: AssetsWeight::<Test>::transfer(),
            pays_fee: Pays::No,
            ..Default::default()
        };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);
        assert_eq!(computed_fee, 0);

        // CHARLIE holds nothing at all.
        assert_eq!(
            EnergyFee::can_withdraw_fee(
                &CHARLIE,
                &assets_transfer_call,
                &dispatch_info,
                computed_fee,
                0
            ),
            Ok(())
        );
    });
}

/// EVM call from ALICE to BOB that transfers nothing.
fn alice_evm_call(max_fee_per_gas: U256) -> RuntimeCall {
    RuntimeCall::EVM(pallet_evm::Call::call {
        source: ALICE.into(),
        target: BOB.into(),
        input: vec![],
        value: U256::zero(),
        gas_limit: 1_000_000,
        max_fee_per_gas,
        max_priority_fee_per_gas: None,
        nonce: None,
        access_list: vec![],
        authorization_list: vec![],
    })
}

#[test]
fn failed_evm_call_keeps_prepaid_fee() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let fee = GetConstantEnergyFee::get();

        // A gas price below the base fee makes the call fail.
        let evm_call = alice_evm_call(DefaultBaseFeePerGas::get() - U256::one());
        let dispatch_info = evm_call.get_dispatch_info();

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &evm_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        let dispatch_error = evm_call
            .dispatch(RuntimeOrigin::signed(ALICE))
            .expect_err("Expected the EVM call to fail");
        assert_eq!(dispatch_error.error, pallet_evm::Error::<Test>::GasPriceTooLow.into());

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &dispatch_error.post_info,
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance - fee);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance);
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(fee)
        );
        assert_eq!(BurnedEnergy::<Test>::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(ReportedEnergyBurn::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: fee }.into());
    });
}

#[test]
fn successful_evm_call_refunds_prepaid_fee() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let fee = GetConstantEnergyFee::get();

        let evm_call = alice_evm_call(DefaultBaseFeePerGas::get());
        let dispatch_info = evm_call.get_dispatch_info();

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &evm_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        let post_dispatch_info = evm_call
            .dispatch(RuntimeOrigin::signed(ALICE))
            .expect("Expected the EVM call to succeed");
        assert_eq!(post_dispatch_info.pays_fee, Pays::No);

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &post_dispatch_info,
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        // The EVM charges the fee once, and the prepaid fee comes back.
        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance - fee);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance);
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(fee)
        );
        assert_eq!(BurnedEnergy::<Test>::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(ReportedEnergyBurn::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(FeeWithdrawals::get(), vec![ALICE, ALICE]);

        System::assert_has_event(
            pallet_evm::Event::<Test>::Executed { address: BOB.into() }.into(),
        );
        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: fee }.into());
        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: 0 }.into());
    });
}

#[test]
fn evm_call_without_energy_buys_energy_for_both_fees() {
    new_test_ext(0).execute_with(|| {
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let fee = GetConstantEnergyFee::get();
        let evm_call = alice_evm_call(DefaultBaseFeePerGas::get());
        let dispatch_info = evm_call.get_dispatch_info();
        // arbitrary number, since it does not influence resulting fee in this case
        let computed_fee = TransactionPayment::compute_fee(1000, &dispatch_info, 0);

        <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &evm_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        // The EVM runner checks the balance before it charges the EVM fee, and only that charge
        // buys missing energy. So the prepayment buys energy for the EVM fee as well and leaves
        // it on the account.
        let vtrs_for_both_fees = VNRG_TO_VTRS_RATE
            .checked_mul_int(2 * fee)
            .expect("Expected to calculate both fees in VTRS");
        assert_eq!(BalancesVNRG::balance(&ALICE), fee);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance - vtrs_for_both_fees);
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);
    });
}

#[test]
fn evm_call_without_funds_for_both_fees_is_rejected() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee).execute_with(|| {
        // ALICE holds energy for the prepaid fee only, and no VTRS to buy the fee the EVM charges.
        BalancesVTRS::set_balance(&ALICE, BalancesVTRS::minimum_balance());
        System::set_block_number(1);

        let evm_call = alice_evm_call(DefaultBaseFeePerGas::get());
        let dispatch_info = evm_call.get_dispatch_info();

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: usize = 1000;

        // The transaction payment extension rejects the call before it withdraws any fee.
        assert_eq!(
            ChargeTransactionPayment::<Test>::from(0)
                .validate_only(
                    RuntimeOrigin::signed(ALICE),
                    &evm_call,
                    &dispatch_info,
                    extrinsic_len,
                    TransactionSource::External,
                    0,
                )
                .err(),
            Some(TransactionValidityError::Invalid(InvalidTransaction::Payment))
        );

        assert_eq!(BalancesVNRG::balance(&ALICE), fee);
        assert_eq!(BalancesVTRS::balance(&ALICE), BalancesVTRS::minimum_balance());
        assert_eq!(BurnedEnergy::<Test>::get(), 0);
        assert_eq!(ReportedEnergyBurn::get(), 0);
        assert!(FeeWithdrawals::get().is_empty());
        assert!(System::events().is_empty());
    });
}

#[test]
fn fee_check_asks_evm_call_for_two_fees() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(2 * fee - 1).execute_with(|| {
        // ALICE has no VTRS to buy energy with, so only her VNRG counts.
        BalancesVTRS::set_balance(&ALICE, BalancesVTRS::minimum_balance());

        let evm_call = alice_evm_call(DefaultBaseFeePerGas::get());
        let dispatch_info = evm_call.get_dispatch_info();

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        assert_eq!(
            EnergyFee::can_withdraw_fee(&ALICE, &evm_call, &dispatch_info, computed_fee, 0),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Payment))
        );

        BalancesVNRG::mint_into(&ALICE, 1).expect("Expected to mint VNRG");
        assert_eq!(
            EnergyFee::can_withdraw_fee(&ALICE, &evm_call, &dispatch_info, computed_fee, 0),
            Ok(())
        );
    });
}

#[test]
fn evm_withdraw_fee_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);

        // fee equals arbitrary number since we don't take it into account
        let withdraw_result = <EnergyFee as OnChargeEVMTransaction<Test>>::withdraw_fee(
            &ALICE.into(),
            1_234_567_890.into(),
        )
        .expect("Expected to withdraw fee");

        assert!(<EnergyFee as OnChargeEVMTransaction<Test>>::correct_and_deposit_fee(
            &ALICE.into(),
            0.into(),
            0.into(),
            withdraw_result
        )
        .is_none());

        let constant_fee = GetConstantEnergyFee::get();
        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance.saturating_sub(constant_fee),
        );
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(constant_fee)
        );

        assert_eq!(
            BurnedEnergy::<Test>::get(),
            Perbill::from_rational(8u32, 10u32).mul_floor(constant_fee)
        );

        System::assert_has_event(
            Event::<Test>::EnergyFeePaid { who: ALICE, amount: constant_fee }.into(),
        );
    });
}

#[test]
fn vtrs_exchange_during_withdraw_evm_fee_works() {
    new_test_ext(0).execute_with(|| {
        System::set_block_number(1);
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);

        // fee equals arbitrary number since we don't take it into account
        assert!(<EnergyFee as OnChargeEVMTransaction<Test>>::withdraw_fee(
            &ALICE.into(),
            1_234_567_890.into(),
        )
        .is_ok());

        let constant_fee = GetConstantEnergyFee::get();
        let vtrs_fee = VNRG_TO_VTRS_RATE
            .checked_mul_int(constant_fee)
            .expect("Expected to calculate missing fee in VTRS");
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance - vtrs_fee);
        assert_eq!(BalancesVNRG::balance(&ALICE), 0);

        System::assert_has_event(
            Event::<Test>::EnergyFeePaid { who: ALICE, amount: GetConstantEnergyFee::get() }.into(),
        );
    });
}

#[test]
fn vtrs_exchange_during_withdraw_fee_with_stock_coefficients_works() {
    new_test_ext(0).execute_with(|| {
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);

        let system_remark_call: RuntimeCall =
            RuntimeCall::System(frame_system::Call::remark { remark: [1u8; 32].to_vec() });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: SystemWeight::<Test>::remark(32), ..Default::default() };

        let extrinsic_len: u32 =
            Extrinsic::new_signed(system_remark_call.clone(), ALICE, (), ()).encode().len() as u32;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        assert!(<EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &system_remark_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .is_ok());

        // We add 1 since VNRG is sufficient and account must have existential
        // balance
        let vtrs_fee = VNRG_TO_VTRS_RATE
            .checked_mul_int(computed_fee)
            .expect("Expected to calculate missing fee in VTRS");

        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance.saturating_sub(vtrs_fee),);
    });
}

#[test]
fn fee_exchange_spends_snrg_before_lnrg() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee / 4).execute_with(|| {
        System::set_block_number(1);
        // VNRG and SNRG cover a quarter of the fee each, LNRG covers the rest.
        StaticEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint SNRG");
        LiquidEnergyAsset::mint_into(&ALICE, fee).expect("Expected to mint LNRG");
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &PostDispatchInfo::default(),
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        assert_eq!(BalancesVNRG::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::total_issuance(), 0);
        assert_eq!(LiquidEnergyAsset::balance(&ALICE), fee / 2);
        assert_eq!(LiquidEnergyAsset::total_issuance(), fee / 2);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance);
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(fee)
        );
        assert_eq!(BurnedEnergy::<Test>::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(ReportedEnergyBurn::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: fee }.into());
    });
}

#[test]
fn fee_exchange_buys_only_shortfall_with_vtrs() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee / 4).execute_with(|| {
        System::set_block_number(1);
        // VNRG, SNRG and LNRG cover a quarter of the fee each, VTRS buys the last quarter.
        StaticEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint SNRG");
        LiquidEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint LNRG");
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        let withdraw_result = <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        assert!(<EnergyFee as OnChargeTransaction<Test>>::correct_and_deposit_fee(
            &ALICE,
            &dispatch_info,
            &PostDispatchInfo::default(),
            computed_fee,
            0,
            withdraw_result
        )
        .is_ok());

        let vtrs_fee = VNRG_TO_VTRS_RATE
            .checked_mul_int(fee / 4)
            .expect("Expected to calculate missing fee in VTRS");

        assert_eq!(BalancesVNRG::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::total_issuance(), 0);
        assert_eq!(LiquidEnergyAsset::balance(&ALICE), 0);
        assert_eq!(LiquidEnergyAsset::total_issuance(), 0);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance - vtrs_fee);
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(fee)
        );
        assert_eq!(BurnedEnergy::<Test>::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(ReportedEnergyBurn::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: fee }.into());
    });
}

#[test]
fn evm_fee_exchange_spends_snrg_before_lnrg() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee / 4).execute_with(|| {
        System::set_block_number(1);
        // VNRG and SNRG cover a quarter of the fee each, LNRG covers the rest.
        StaticEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint SNRG");
        LiquidEnergyAsset::mint_into(&ALICE, fee).expect("Expected to mint LNRG");
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);

        // fee equals arbitrary number since we don't take it into account
        let withdraw_result = <EnergyFee as OnChargeEVMTransaction<Test>>::withdraw_fee(
            &ALICE.into(),
            1_234_567_890.into(),
        )
        .expect("Expected to withdraw fee");

        assert!(<EnergyFee as OnChargeEVMTransaction<Test>>::correct_and_deposit_fee(
            &ALICE.into(),
            0.into(),
            0.into(),
            withdraw_result
        )
        .is_none());

        assert_eq!(BalancesVNRG::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::total_issuance(), 0);
        assert_eq!(LiquidEnergyAsset::balance(&ALICE), fee / 2);
        assert_eq!(LiquidEnergyAsset::total_issuance(), fee / 2);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance);
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(fee)
        );
        assert_eq!(BurnedEnergy::<Test>::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(ReportedEnergyBurn::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: fee }.into());
    });
}

#[test]
fn evm_fee_exchange_buys_only_shortfall_with_vtrs() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee / 4).execute_with(|| {
        System::set_block_number(1);
        // VNRG, SNRG and LNRG cover a quarter of the fee each, VTRS buys the last quarter.
        StaticEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint SNRG");
        LiquidEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint LNRG");
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);

        // fee equals arbitrary number since we don't take it into account
        let withdraw_result = <EnergyFee as OnChargeEVMTransaction<Test>>::withdraw_fee(
            &ALICE.into(),
            1_234_567_890.into(),
        )
        .expect("Expected to withdraw fee");

        assert!(<EnergyFee as OnChargeEVMTransaction<Test>>::correct_and_deposit_fee(
            &ALICE.into(),
            0.into(),
            0.into(),
            withdraw_result
        )
        .is_none());

        let vtrs_fee = VNRG_TO_VTRS_RATE
            .checked_mul_int(fee / 4)
            .expect("Expected to calculate missing fee in VTRS");

        assert_eq!(BalancesVNRG::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::balance(&ALICE), 0);
        assert_eq!(StaticEnergyAsset::total_issuance(), 0);
        assert_eq!(LiquidEnergyAsset::balance(&ALICE), 0);
        assert_eq!(LiquidEnergyAsset::total_issuance(), 0);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance - vtrs_fee);
        assert_eq!(
            BalancesVNRG::balance(&FEE_DEST),
            Perbill::from_rational(2u32, 10u32).mul_floor(fee)
        );
        assert_eq!(BurnedEnergy::<Test>::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(ReportedEnergyBurn::get(), Perbill::from_rational(8u32, 10u32).mul_floor(fee));
        assert_eq!(FeeWithdrawals::get(), vec![ALICE]);

        System::assert_has_event(Event::<Test>::EnergyFeePaid { who: ALICE, amount: fee }.into());
    });
}

#[test]
fn fee_withdrawal_fails_without_enough_vtrs() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(0).execute_with(|| {
        // CHARLIE holds no energy and only half of the VTRS needed to buy the fee.
        let vtrs_balance = VNRG_TO_VTRS_RATE
            .checked_mul_int(fee / 2)
            .expect("Expected to calculate fee in VTRS");
        BalancesVTRS::mint_into(&CHARLIE, vtrs_balance).expect("Expected to mint VTRS");
        System::set_block_number(1);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

        // arbitrary number, since it does not influence resulting fee in this case
        let extrinsic_len: u32 = 1000;

        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        assert_eq!(
            <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
                &CHARLIE,
                &assets_transfer_call,
                &dispatch_info,
                computed_fee,
                0,
            )
            .err(),
            Some(TransactionValidityError::Invalid(InvalidTransaction::Payment))
        );

        assert_eq!(BalancesVNRG::balance(&CHARLIE), 0);
        assert_eq!(BalancesVTRS::balance(&CHARLIE), vtrs_balance);
        assert_eq!(ReportedEnergyBurn::get(), 0);
        assert!(FeeWithdrawals::get().is_empty());
        assert!(System::events().is_empty());
    });
}

#[test]
fn evm_fee_withdrawal_fails_without_enough_vtrs() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(0).execute_with(|| {
        // CHARLIE holds no energy and only half of the VTRS needed to buy the fee.
        let vtrs_balance = VNRG_TO_VTRS_RATE
            .checked_mul_int(fee / 2)
            .expect("Expected to calculate fee in VTRS");
        BalancesVTRS::mint_into(&CHARLIE, vtrs_balance).expect("Expected to mint VTRS");
        System::set_block_number(1);

        // fee equals arbitrary number since we don't take it into account
        assert_eq!(
            <EnergyFee as OnChargeEVMTransaction<Test>>::withdraw_fee(
                &CHARLIE.into(),
                1_234_567_890.into(),
            )
            .err()
            .map(DispatchError::from),
            Some(pallet_evm::Error::<Test>::BalanceLow.into())
        );

        assert_eq!(BalancesVNRG::balance(&CHARLIE), 0);
        assert_eq!(BalancesVTRS::balance(&CHARLIE), vtrs_balance);
        assert_eq!(ReportedEnergyBurn::get(), 0);
        assert!(FeeWithdrawals::get().is_empty());
        assert!(System::events().is_empty());
    });
}

#[test]
fn fee_parts_quote_vtrs_only_for_energy_shortfall() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(fee / 4).execute_with(|| {
        let initial_vtrs_balance: Balance = BalancesVTRS::balance(&ALICE);
        let vtrs_for = |energy: Balance| {
            VNRG_TO_VTRS_RATE
                .checked_mul_int(energy)
                .expect("Expected to calculate fee in VTRS")
        };

        assert_eq!(
            EnergyFee::calculate_fee_parts(&ALICE, fee),
            Some((fee / 4, vtrs_for(3 * fee / 4)))
        );

        StaticEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint SNRG");
        LiquidEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint LNRG");
        assert_eq!(
            EnergyFee::calculate_fee_parts(&ALICE, fee),
            Some((3 * fee / 4, vtrs_for(fee / 4)))
        );

        LiquidEnergyAsset::mint_into(&ALICE, fee / 4).expect("Expected to mint LNRG");
        assert_eq!(EnergyFee::calculate_fee_parts(&ALICE, fee), Some((fee, 0)));

        assert_eq!(BalancesVNRG::balance(&ALICE), fee / 4);
        assert_eq!(StaticEnergyAsset::balance(&ALICE), fee / 4);
        assert_eq!(LiquidEnergyAsset::balance(&ALICE), fee / 2);
        assert_eq!(BalancesVTRS::balance(&ALICE), initial_vtrs_balance);
    });
}

/// A call charged the flat fee, its dispatch info and the weight fee the flat fee replaces.
fn flat_fee_call() -> (RuntimeCall, DispatchInfo, Balance) {
    let assets_transfer_call: RuntimeCall = RuntimeCall::Assets(pallet_assets::Call::transfer {
        id: VNRG.into(),
        target: BOB,
        amount: 1,
    });

    let dispatch_info: DispatchInfo =
        DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };

    // arbitrary number, since it does not influence resulting fee in this case
    let extrinsic_len: u32 = 1000;

    let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

    (assets_transfer_call, dispatch_info, computed_fee)
}

#[test]
fn fee_check_counts_snrg_and_lnrg() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(0).execute_with(|| {
        let (call, dispatch_info, computed_fee) = flat_fee_call();

        // CHARLIE has no VTRS to buy energy with, only the existential deposit.
        BalancesVTRS::mint_into(&CHARLIE, BalancesVTRS::minimum_balance())
            .expect("Expected to mint VTRS");
        BalancesVNRG::mint_into(&CHARLIE, fee / 2).expect("Expected to mint VNRG");
        StaticEnergyAsset::mint_into(&CHARLIE, fee / 4).expect("Expected to mint SNRG");
        assert_eq!(
            EnergyFee::can_withdraw_fee(&CHARLIE, &call, &dispatch_info, computed_fee, 0),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Payment))
        );

        LiquidEnergyAsset::mint_into(&CHARLIE, fee / 4).expect("Expected to mint LNRG");
        assert_eq!(
            EnergyFee::can_withdraw_fee(&CHARLIE, &call, &dispatch_info, computed_fee, 0),
            Ok(())
        );

        // The check exchanges nothing.
        assert_eq!(BalancesVNRG::balance(&CHARLIE), fee / 2);
        assert_eq!(StaticEnergyAsset::balance(&CHARLIE), fee / 4);
        assert_eq!(LiquidEnergyAsset::balance(&CHARLIE), fee / 4);
    });
}

#[test]
fn fee_check_leaves_existential_deposit() {
    let fee = GetConstantEnergyFee::get();
    new_test_ext(0).execute_with(|| {
        let (call, dispatch_info, computed_fee) = flat_fee_call();
        let existential_deposit = BalancesVTRS::minimum_balance();
        let fee_in_vtrs = VNRG_TO_VTRS_RATE
            .checked_mul_int(fee)
            .expect("Expected to calculate fee in VTRS");

        // Buying the fee would take one unit of CHARLIE's existential deposit.
        BalancesVTRS::mint_into(&CHARLIE, fee_in_vtrs + existential_deposit - 1)
            .expect("Expected to mint VTRS");
        assert_eq!(
            EnergyFee::can_withdraw_fee(&CHARLIE, &call, &dispatch_info, computed_fee, 0),
            Err(TransactionValidityError::Invalid(InvalidTransaction::Payment))
        );

        BalancesVTRS::mint_into(&CHARLIE, 1).expect("Expected to mint VTRS");
        assert_eq!(
            EnergyFee::can_withdraw_fee(&CHARLIE, &call, &dispatch_info, computed_fee, 0),
            Ok(())
        );

        // The check buys nothing.
        assert_eq!(BalancesVNRG::balance(&CHARLIE), 0);
        assert_eq!(BalancesVTRS::balance(&CHARLIE), fee_in_vtrs + existential_deposit);

        // The withdrawal it lets through leaves the existential deposit.
        <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &CHARLIE,
            &call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");
        assert_eq!(BalancesVNRG::balance(&CHARLIE), 0);
        assert_eq!(BalancesVTRS::balance(&CHARLIE), existential_deposit);
    });
}

#[test]
#[allow(deprecated)]
fn check_burned_energy_threshold_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        let transfer_amount: Balance = 1_000_000_000;
        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });
        let dispatch_info: DispatchInfo =
            DispatchInfo { call_weight: AssetsWeight::<Test>::transfer(), ..Default::default() };
        let extrinsic_len: usize = 1000;

        let extension: CheckEnergyFee<Test> = CheckEnergyFee::new();
        assert!(extension
            .clone()
            .pre_dispatch(&ALICE, &assets_transfer_call, &dispatch_info, extrinsic_len)
            .is_ok());

        BurnedEnergyThreshold::<Test>::put(1_000_000_001);
        assert!(extension
            .clone()
            .pre_dispatch(&ALICE, &assets_transfer_call, &dispatch_info, extrinsic_len)
            .is_ok());

        BurnedEnergyThreshold::<Test>::put(999_999_999);
        assert_eq!(
            extension.pre_dispatch(&ALICE, &assets_transfer_call, &dispatch_info, extrinsic_len),
            Err(TransactionValidityError::Invalid(InvalidTransaction::ExhaustsResources))
        );
    });
}

#[test]
fn reset_burned_energy_on_init_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        BurnedEnergy::<Test>::put(1_234_567_890);
        EnergyFee::on_initialize(1);
        assert_eq!(EnergyFee::burned_energy(), 0);
    });
}

#[test]
fn update_burned_energy_threshold_works() {
    new_test_ext(0).execute_with(|| {
        System::set_block_number(1);
        assert_eq!(EnergyFee::burned_energy_threshold(), None);
        let new_threshold = 1_234_567_890;
        assert_eq!(
            EnergyFee::update_burned_energy_threshold(
                RawOrigin::Signed(ALICE).into(),
                new_threshold
            ),
            Err(DispatchError::BadOrigin.into())
        );
        EnergyFee::update_burned_energy_threshold(RawOrigin::Root.into(), new_threshold)
            .expect("Expected to set a new burned energy threshold");

        System::assert_last_event(
            Event::<Test>::BurnedEnergyThresholdUpdated { new_threshold }.into(),
        );

        assert_eq!(EnergyFee::burned_energy_threshold(), Some(new_threshold));
    });
}

#[test]
fn update_block_fulness_threshold_works() {
    new_test_ext(0).execute_with(|| {
        System::set_block_number(1);
        assert_eq!(EnergyFee::block_fullness_threshold(), Perquintill::one());
        let new_threshold = Perquintill::from_parts(1_234_567_890);
        assert_eq!(
            EnergyFee::update_block_fullness_threshold(
                RawOrigin::Signed(ALICE).into(),
                new_threshold
            ),
            Err(DispatchError::BadOrigin.into())
        );
        EnergyFee::update_block_fullness_threshold(RawOrigin::Root.into(), new_threshold)
            .expect("Expected to set a new block fullness threshold");

        System::assert_last_event(
            Event::<Test>::BlockFullnessThresholdUpdated { new_threshold }.into(),
        );

        assert_eq!(EnergyFee::block_fullness_threshold(), new_threshold);
    });
}

#[test]
fn update_upper_fee_multiplier_works() {
    new_test_ext(0).execute_with(|| {
        System::set_block_number(1);
        assert_eq!(EnergyFee::upper_fee_multiplier(), Multiplier::one());
        let new_multiplier = Multiplier::from(1_234_567_890);
        assert_eq!(
            EnergyFee::update_upper_fee_multiplier(RawOrigin::Signed(ALICE).into(), new_multiplier),
            Err(DispatchError::BadOrigin.into())
        );
        EnergyFee::update_upper_fee_multiplier(RawOrigin::Root.into(), new_multiplier)
            .expect("Expected to set a upper fee multiplier");

        System::assert_last_event(
            Event::<Test>::UpperFeeMultiplierUpdated { new_multiplier }.into(),
        );

        assert_eq!(EnergyFee::upper_fee_multiplier(), new_multiplier);
    });
}

#[test]
fn fee_multiplier_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let initial_fee_multiplier = TransactionPayment::next_fee_multiplier();
        assert_eq!(initial_fee_multiplier, Multiplier::one());

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo = assets_transfer_call.get_dispatch_info();
        let extrinsic_len: u32 = 1000;
        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        let constant_fee_1 = initial_fee_multiplier.saturating_mul_int(GetConstantEnergyFee::get());

        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance - constant_fee_1,);

        let new_multiplier = Multiplier::from(2);
        EnergyFee::update_upper_fee_multiplier(RawOrigin::Root.into(), new_multiplier)
            .expect("Expected to set a upper fee multiplier");

        TransactionPayment::on_finalize(1);
        assert_eq!(TransactionPayment::next_fee_multiplier(), initial_fee_multiplier);

        // Update block fullness threshold
        let block_fullness_threshold = Perquintill::from_percent(50);
        EnergyFee::update_block_fullness_threshold(RuntimeOrigin::root(), block_fullness_threshold)
            .expect("Expected to update block fullness threshold");

        // Set block weight to be equal to the block weight threshold
        let mock_block_weight = calculate_block_weight_based_on_threshold(block_fullness_threshold);
        System::set_block_consumed_resources(mock_block_weight, 0);

        TransactionPayment::on_finalize(1);
        assert_eq!(TransactionPayment::next_fee_multiplier(), new_multiplier);

        let constant_fee_2 = new_multiplier.saturating_mul_int(GetConstantEnergyFee::get());

        <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");
        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance - constant_fee_1 - constant_fee_2,
        );
    });
}

#[test]
fn fee_multiplier_works_for_evm() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        System::set_block_number(1);
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);

        let new_multiplier = Multiplier::from(2);
        EnergyFee::update_upper_fee_multiplier(RawOrigin::Root.into(), new_multiplier)
            .expect("Expected to set a upper fee multiplier");

        // Update block fullness threshold
        let block_fullness_threshold = Perquintill::from_percent(50);
        EnergyFee::update_block_fullness_threshold(RuntimeOrigin::root(), block_fullness_threshold)
            .expect("Expected to update block fullness threshold");

        // Set block weight to be equal to the block weight threshold
        let mock_block_weight = calculate_block_weight_based_on_threshold(block_fullness_threshold);
        System::set_block_consumed_resources(mock_block_weight, 0);

        TransactionPayment::on_finalize(1);
        assert_eq!(TransactionPayment::next_fee_multiplier(), new_multiplier);

        assert!(<EnergyFee as OnChargeEVMTransaction<Test>>::withdraw_fee(
            &ALICE.into(),
            1_234_567_890.into(),
        )
        .is_ok());

        let constant_fee = new_multiplier.saturating_mul_int(GetConstantEnergyFee::get());
        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance.saturating_sub(constant_fee),
        );
        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance - constant_fee,);
    });
}

#[test]
fn update_base_fee_works() {
    new_test_ext(INITIAL_ENERGY_BALANCE).execute_with(|| {
        let initial_energy_balance: Balance = BalancesVNRG::balance(&ALICE);
        let transfer_amount: Balance = 1_000_000_000;

        let assets_transfer_call: RuntimeCall =
            RuntimeCall::Assets(pallet_assets::Call::transfer {
                id: VNRG.into(),
                target: BOB,
                amount: transfer_amount,
            });

        let dispatch_info: DispatchInfo = assets_transfer_call.get_dispatch_info();
        let extrinsic_len: u32 = 1000;
        let computed_fee = TransactionPayment::compute_fee(extrinsic_len, &dispatch_info, 0);

        <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        let constant_fee_1 = GetConstantEnergyFee::get();
        assert_eq!(BalancesVNRG::balance(&ALICE), initial_energy_balance - constant_fee_1,);

        let constant_fee_2 = 100;
        assert_eq!(
            EnergyFee::update_base_fee(RawOrigin::Signed(ALICE).into(), constant_fee_2),
            Err(DispatchError::BadOrigin.into())
        );
        assert_eq!(EnergyFee::base_fee(), constant_fee_1);

        EnergyFee::update_base_fee(RuntimeOrigin::root(), constant_fee_2)
            .expect("Expected to set a new base fee");

        <EnergyFee as OnChargeTransaction<Test>>::withdraw_fee(
            &ALICE,
            &assets_transfer_call,
            &dispatch_info,
            computed_fee,
            0,
        )
        .expect("Expected to withdraw fee");

        assert_eq!(
            BalancesVNRG::balance(&ALICE),
            initial_energy_balance - constant_fee_1 - constant_fee_2,
        );
    });
}

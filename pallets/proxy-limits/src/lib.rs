// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Alexander Pastushenka

//! Spending limits, validity windows and recipient lists for the proxies of [`pallet_proxy`].

#![cfg_attr(not(feature = "std"), no_std)]

pub use pallet::*;

#[frame_support::pallet]
pub mod pallet {
    #[pallet::pallet]
    pub struct Pallet<T>(_);

    #[pallet::config]
    pub trait Config: frame_system::Config + pallet_proxy::Config {}
}

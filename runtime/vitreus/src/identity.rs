//! The record of `pallet_identity`, with the fields of the People chains.

use enumflags2::{bitflags, BitFlags};
use pallet_identity::{Data, IdentityInformationProvider};
use parity_scale_codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use scale_info::TypeInfo;
use sp_runtime::RuntimeDebug;

/// A field of [`IdentityInfo`], as a bit of the `fields` that a registrar sets with `set_fields`.
// The chain keeps those `fields` as a plain `u64`, so apps read its bits as the People chains
// number them. The bits follow the order of the variants, so reordering them breaks that numbering.
#[bitflags]
#[repr(u64)]
#[derive(Clone, Copy, PartialEq, Eq, RuntimeDebug)]
pub enum IdentityField {
    Display,
    Legal,
    Web,
    Matrix,
    Email,
    PgpFingerprint,
    Image,
    Twitter,
    GitHub,
    Discord,
}

/// The fields of an identity record, the same as on the People chains.
///
/// Text fields hold up to 32 bytes of UTF-8.
// Changing the fields, their order or their types needs a migration of `IdentityOf`, and clients
// that know the People record stop reading ours.
#[derive(
    Clone,
    Decode,
    DecodeWithMemTracking,
    Default,
    Encode,
    Eq,
    MaxEncodedLen,
    PartialEq,
    RuntimeDebug,
    TypeInfo,
)]
pub struct IdentityInfo {
    /// The name that wallets and explorers show for the account.
    pub display: Data,
    /// The legal name of the person or entity behind the account.
    pub legal: Data,
    /// A website, such as `https://example.com`.
    pub web: Data,
    /// A Matrix user ID, such as `@alice:matrix.org`.
    pub matrix: Data,
    /// An email address, such as `alice@example.com`.
    pub email: Data,
    /// The 20-byte fingerprint of a version 4 PGP key.
    pub pgp_fingerprint: Option<[u8; 20]>,
    /// A link to a logo or a photo, such as `https://example.com/logo.png`.
    pub image: Data,
    /// A Twitter/X username, such as `@alice`.
    pub twitter: Data,
    /// A GitHub username, such as `alice`.
    pub github: Data,
    /// A Discord username, such as `alice`.
    pub discord: Data,
}

impl IdentityInfo {
    fn fields(&self) -> BitFlags<IdentityField> {
        let Self {
            display,
            legal,
            web,
            matrix,
            email,
            pgp_fingerprint,
            image,
            twitter,
            github,
            discord,
        } = self;

        [
            (IdentityField::Display, display),
            (IdentityField::Legal, legal),
            (IdentityField::Web, web),
            (IdentityField::Matrix, matrix),
            (IdentityField::Email, email),
            (IdentityField::Image, image),
            (IdentityField::Twitter, twitter),
            (IdentityField::GitHub, github),
            (IdentityField::Discord, discord),
        ]
        .into_iter()
        .filter_map(|(field, data)| (!data.is_none()).then_some(field))
        .chain(pgp_fingerprint.map(|_| IdentityField::PgpFingerprint))
        .collect()
    }
}

impl IdentityInformationProvider for IdentityInfo {
    type FieldsIdentifier = u64;

    fn has_identity(&self, fields: Self::FieldsIdentifier) -> bool {
        BitFlags::<IdentityField>::from_bits(fields)
            .is_ok_and(|wanted| self.fields().contains(wanted))
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn create_identity_info() -> Self {
        // The largest record: every text field at the 32 bytes `Data::Raw` holds.
        let text = Data::Raw(alloc::vec![0; 32].try_into().expect("32 bytes fit into `Data::Raw`"));
        Self {
            display: text.clone(),
            legal: text.clone(),
            web: text.clone(),
            matrix: text.clone(),
            email: text.clone(),
            pgp_fingerprint: Some([0; 20]),
            image: text.clone(),
            twitter: text.clone(),
            github: text.clone(),
            discord: text,
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn all_fields() -> Self::FieldsIdentifier {
        BitFlags::<IdentityField>::all().bits()
    }
}

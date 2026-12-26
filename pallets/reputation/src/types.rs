use core::ops::{Add, Deref, DerefMut, Range};

use libm::{ceil, pow};
use parity_scale_codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use scale_info::TypeInfo;
use sp_runtime::traits::{SaturatedConversion, Zero};

/// The number of reputation points per block is the basic amount of reputation, which is used to
/// calculate everything else.
pub const REPUTATION_POINTS_PER_BLOCK: ReputationPoint = ReputationPoint(24);

/// The number of reputation points per 24 hours.
///
/// Given that a slot duration is 6000 ms per block (for BABE), we have 60_000 / 6000 blocks per
/// minute, so:
///
/// REPUTATION_POINTS_PER_BLOCK * 10 blocks/minute * 60 minutes * 24 hours
pub const REPUTATION_POINTS_PER_DAY: ReputationPoint =
    ReputationPoint(REPUTATION_POINTS_PER_BLOCK.0 * 10 * 60 * 24);

/// The number of reputation points per 30 days.
const REPUTATION_POINTS_PER_MONTH: ReputationPoint =
    ReputationPoint(REPUTATION_POINTS_PER_DAY.0 * 30);

/// The number of reputation points per 12 months.
const REPUTATION_POINTS_PER_YEAR: ReputationPoint =
    ReputationPoint(REPUTATION_POINTS_PER_MONTH.0 * 12);

/// The exponent of the curve in [`ReputationPoint::from_rank`].
const CURVATURE: f64 = 1.6;

/// The number of years of points for time that [`ULTRAMODERN_3_POINTS`] equals.
const NORMAL: f64 = 2.0;

/// The points of Ultramodern 3, the rank that the curve in [`ReputationPoint::from_rank`] is scaled
/// to.
const ULTRAMODERN_3_POINTS: ReputationPoint =
    ReputationPoint((REPUTATION_POINTS_PER_YEAR.0 as f64 * NORMAL) as u64);

/// The overall rank of Ultramodern 3.
const RANKS_PER_U3: u8 = 9;

/// The number of ranks per tier.
pub const RANKS_PER_TIER: u8 = 3;

/// The reputation of an account, as [`AccountReputation`](crate::AccountReputation) stores it.
#[derive(
    Clone,
    Encode,
    Decode,
    serde::Deserialize,
    serde::Serialize,
    PartialEq,
    Eq,
    MaxEncodedLen,
    TypeInfo,
)]
#[cfg_attr(test, derive(Debug))]
pub struct ReputationRecord {
    /// The points and the tier.
    pub reputation: Reputation,
    /// The block number up to which the points for time are added.
    pub updated: u64,
}

impl ReputationRecord {
    /// Create a new reputation with the given block number.
    pub fn with_blocknumber(updated: u64) -> Self {
        Self { reputation: Default::default(), updated }
    }

    /// Create a new reputation with the current block number.
    ///
    /// Shouldn't be called outside of externalities context.
    pub fn with_now<T: crate::Config>() -> Self {
        Self::with_blocknumber(frame_system::Pallet::<T>::block_number().saturated_into())
    }

    /// Update the reputation points for the range between `Self::updated` and `block_number`.
    pub fn update_with_block_number(&mut self, block_number: u64) {
        let reward = Self::calculate(self.updated, block_number);
        self.reputation.increase(reward.into());
        self.updated = block_number;
    }

    /// The reputation at `block_number`, with the points for time up to it.
    pub fn reputation_at(mut self, block_number: u64) -> Reputation {
        self.update_with_block_number(block_number);
        self.reputation
    }

    /// Add `points` to the reputation at `block_number`, with the points for time up to it.
    pub fn increase_at(&mut self, block_number: u64, points: ReputationPoint) {
        self.update_with_block_number(block_number);
        self.reputation.increase(points);
    }

    /// Take `points` from the reputation at `block_number`, with the points for time up to it.
    pub fn decrease_at(&mut self, block_number: u64, points: ReputationPoint) {
        self.update_with_block_number(block_number);
        self.reputation.decrease(points);
    }

    /// Calculate reputation points for the range between `start` and `end` blocks.
    fn calculate(start: u64, end: u64) -> u64 {
        if end <= start {
            return 0;
        }

        let difference = end - start;
        crate::REPUTATION_POINTS_PER_BLOCK.saturating_mul(difference.saturated_into())
    }
}

/// The reputation points of an account and its tier.
///
/// Reputations compare by tier first, then by the rank within the tier, and by points only when
/// both are the same. A reputation without a tier is lower than any with one. Because of the zero
/// rank, a higher reputation can have fewer points than a lower one.
#[derive(
    Clone,
    Debug,
    Decode,
    DecodeWithMemTracking,
    Default,
    Encode,
    Eq,
    MaxEncodedLen,
    Ord,
    PartialEq,
    PartialOrd,
    TypeInfo,
    serde::Deserialize,
    serde::Serialize,
)]
pub struct Reputation {
    // The field order defines the derived `Ord`.
    /// The reputation tier.
    pub(crate) tier: Option<ReputationTier>,
    /// The amount of reputation points.
    pub(crate) points: ReputationPoint,
}

impl Reputation {
    /// Increase reputation by the given amount of points.
    pub fn increase(&mut self, points: ReputationPoint) {
        let new_points = self.points.saturating_add(*points).into();
        self.update(new_points);
    }

    /// Decrease reputation by the given amount of points.
    pub fn decrease(&mut self, points: ReputationPoint) {
        let new_points = self.points.saturating_sub(*points).into();
        self.update(new_points);
    }

    /// Update reputation with given points.
    pub fn update(&mut self, new_points: ReputationPoint) {
        self.tier = ReputationTier::with_rank_relative_to(self.tier, new_points);
        self.points = new_points;
    }

    /// Get the `ReputationTier`.
    pub fn tier(&self) -> Option<ReputationTier> {
        self.tier
    }

    /// Get the reputation points.
    pub fn points(&self) -> ReputationPoint {
        self.points
    }
}

impl From<ReputationTier> for Reputation {
    fn from(tier: ReputationTier) -> Self {
        Self { tier: Some(tier), points: ReputationPoint::from_rank(tier.rank()) }
    }
}

impl From<ReputationPoint> for Reputation {
    fn from(points: ReputationPoint) -> Self {
        Self { tier: ReputationTier::try_from_rank(points.rank()), points }
    }
}

impl From<u64> for Reputation {
    fn from(points: u64) -> Self {
        let points = ReputationPoint(points);
        Self { tier: ReputationTier::try_from_rank(points.rank()), points }
    }
}

/// The reputation level of an account.
///
/// Each variant holds the account's rank relative to the tier. Vanguard and Trailblazer have
/// [`RANKS_PER_TIER`] ranks each, and Ultramodern has all the ranks above them. The zero rank
/// means that the points fell below the tier's first rank, but [`Reputation::update`] keeps the
/// account in the tier while they stay above the minimum of the middle rank of the tier below.
#[derive(
    Clone,
    Copy,
    Debug,
    Decode,
    DecodeWithMemTracking,
    Encode,
    Eq,
    MaxEncodedLen,
    Ord,
    PartialEq,
    PartialOrd,
    TypeInfo,
    serde::Deserialize,
    serde::Serialize,
)]
pub enum ReputationTier {
    /// The lowest tier.
    Vanguard(u8),
    /// The middle tier.
    Trailblazer(u8),
    /// The highest tier.
    Ultramodern(u8),
}

impl ReputationTier {
    /// Init tier from rank.
    ///
    /// If the rank is 0, returns `None`.
    fn try_from_rank(rank: u8) -> Option<Self> {
        if rank == 0 {
            return None;
        }

        Some(match rank {
            r if r <= RANKS_PER_TIER => Self::Vanguard(rank),
            r if r > RANKS_PER_TIER && r <= RANKS_PER_TIER * 2 => {
                Self::Trailblazer(rank - RANKS_PER_TIER)
            },
            _ => Self::Ultramodern(rank - RANKS_PER_TIER * 2),
        })
    }

    /// Get the rank.
    pub fn rank(&self) -> u8 {
        let offset = self.tier_index().saturating_mul(RANKS_PER_TIER);
        self.relative_rank().saturating_add(offset)
    }

    /// Get the rank relative to the tier (i.e. Vanguard, Trailblazer or Ultramodern)
    fn relative_rank(&self) -> u8 {
        match self {
            Self::Vanguard(rank) => *rank,
            Self::Trailblazer(rank) => *rank,
            Self::Ultramodern(rank) => *rank,
        }
    }

    /// Vanguard - 0, Trailblazer - 1, Ultramodern - 2
    fn tier_index(&self) -> u8 {
        match self {
            Self::Vanguard(_) => 0,
            Self::Trailblazer(_) => 1,
            Self::Ultramodern(_) => 2,
        }
    }

    /// The tier of an account in the tier `previous` whose points change to `new_points`.
    ///
    /// The account may keep `previous` at the zero rank, as [`ReputationTier`] describes.
    fn with_rank_relative_to(previous: Option<Self>, new_points: ReputationPoint) -> Option<Self> {
        if let Some(tier) = previous {
            if tier.zero_rank_range().is_some_and(|range| range.contains(&new_points)) {
                return Some(tier.with_zero_rank());
            }
        }

        Self::try_from_rank(new_points.rank())
    }

    /// The same tier with zero rank.
    fn with_zero_rank(&self) -> Self {
        match self {
            Self::Vanguard(_) => Self::Vanguard(0),
            Self::Trailblazer(_) => Self::Trailblazer(0),
            Self::Ultramodern(_) => Self::Ultramodern(0),
        }
    }

    /// The points at which an account at the zero rank of this tier stays in the tier.
    ///
    /// The range starts one point above the minimum of the middle rank of the tier below and ends
    /// before the tier's first rank. `None` for Vanguard, which has no zero rank.
    fn zero_rank_range(&self) -> Option<Range<ReputationPoint>> {
        let middle = RANKS_PER_TIER.div_ceil(2);
        let (middle_below, first_rank) = match self {
            Self::Vanguard(_) => return None,
            Self::Trailblazer(_) => (Self::Vanguard(middle), Self::Trailblazer(1)),
            Self::Ultramodern(_) => (Self::Trailblazer(middle), Self::Ultramodern(1)),
        };
        let start = ReputationPoint::new(ReputationPoint::from(middle_below).saturating_add(1));
        Some(start..first_rank.into())
    }
}

/// The reputation points type.
#[derive(
    Clone,
    Copy,
    Debug,
    Decode,
    DecodeWithMemTracking,
    Default,
    Encode,
    Eq,
    MaxEncodedLen,
    Ord,
    PartialEq,
    PartialOrd,
    TypeInfo,
    serde::Deserialize,
    serde::Serialize,
)]
pub struct ReputationPoint(pub u64);

impl ReputationPoint {
    /// Create new reputation points.
    pub const fn new(points: u64) -> Self {
        Self(points)
    }

    /// Init reputation points from rank.
    ///
    /// The points are `ULTRAMODERN_3_POINTS * (rank / RANKS_PER_U3) ^ CURVATURE`.
    pub fn from_rank(rank: u8) -> Self {
        ReputationPoint(
            (ULTRAMODERN_3_POINTS.0 as f64
                * pow(f64::from(rank) / f64::from(RANKS_PER_U3), CURVATURE)) as u64,
        )
    }

    /// The corresponding reputation rank.
    pub fn rank(&self) -> u8 {
        let res = libm::pow(self.0 as f64 / ULTRAMODERN_3_POINTS.0 as f64, 1. / CURVATURE)
            * RANKS_PER_U3 as f64;
        let resulting_rank = ceil(res) as u8;
        if &ReputationPoint::from_rank(resulting_rank) > self {
            resulting_rank.saturating_sub(1)
        } else {
            resulting_rank
        }
    }
}

impl From<ReputationTier> for ReputationPoint {
    fn from(tier: ReputationTier) -> Self {
        Self::from_rank(tier.rank())
    }
}

impl From<u64> for ReputationPoint {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl Deref for ReputationPoint {
    type Target = u64;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ReputationPoint {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl AsRef<u64> for ReputationPoint {
    fn as_ref(&self) -> &u64 {
        &self.0
    }
}

impl Add for ReputationPoint {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0)
    }
}

impl Zero for ReputationPoint {
    fn zero() -> Self {
        Self(0)
    }
    fn is_zero(&self) -> bool {
        self.0 == 0
    }
}

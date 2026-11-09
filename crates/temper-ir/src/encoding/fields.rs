//! Reading and writing a kind's fields in a row (S-IR-03), proved once for each count of fields over
//! types it knows nothing of, so that a kind's own proof needs no reasoning about the bytes of its
//! parts. `fieldsN` is closed for the same reason: the theorems read it through `lemma_fieldsN`.

use alloc::vec::Vec;

use crate::encoding::{Canonical, spent};
//@ use crate::encoding::{holds_at, lemma_holds_at_both, lemma_subrange_join};
use crate::errors::InputError;
use crate::limits::DepthLeft;
//@ use vstd::prelude::*;

//@ verus! {

/// What writing a value gives.
pub(crate) type Wrote = Result<(), InputError>;

/// What reading a value gives: it, and where what follows it starts.
pub(crate) type Reads<T> = Result<(T, usize), InputError>;

//@ /// One part, under a name that says nothing of its bytes to a kind's proof.
//@ pub closed spec fn fields1<A: Canonical>(a: A) -> Seq<u8> { a.encoded() }

//@ pub proof fn lemma_fields1<A: Canonical>(a: A)
//@     ensures fields1(a) == a.encoded(),
//@ {
//@ }

//@ /// 2 parts in a row.
//@ pub closed spec fn fields2<A: Canonical, B: Canonical>(a: A, b: B) -> Seq<u8> { a.encoded() + b.encoded() }

//@ pub proof fn lemma_fields2<A: Canonical, B: Canonical>(a: A, b: B)
//@     ensures fields2(a, b) == a.encoded() + b.encoded(),
//@ {
//@ }

/// Writes 2 parts in a row.
pub(crate) fn write2<A: Canonical, B: Canonical>(
    a: &A,
    b: &B,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields2(*a, *b),
{
    let below = spent(depth.deeper())?;
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields2(*a, *b));
    Ok(())
}

/// What reading 2 parts gives.
pub(crate) type Read2<A, B> = Result<((A, B), usize), InputError>;

/// Reads 2 parts in a row.
pub(crate) fn read2<A: Canonical, B: Canonical>(input: &[u8], at: usize, depth: DepthLeft) -> Read2<A, B>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.0.is_value((depth.left() - 1) as nat)
//@         && found.1.is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields2(found.0, found.1),
//@     forall|a: A, b: B| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields2(a, b))
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&a) && found.1.same_as(&b)
//@             && next == at + fields2(a, b).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = A::decode(input, at, below.child())?;
    let (got_b, n2) = B::decode(input, n1, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@ }
    Ok(((got_a, got_b), n2))
}

/// A kind that is 2 parts in a row, whose writing and reading are said once for every such kind.
pub(crate) trait Parts2: Sized {
    type A: Canonical;
    type B: Canonical;
    //@ spec fn a(&self) -> Self::A;
    //@ spec fn b(&self) -> Self::B;

    /// Its parts.
    fn parts(&self) -> (&Self::A, &Self::B)
//@ ensures *result.0 == self.a(), *result.1 == self.b(),
    ;

    /// The kind these parts make.
    fn of(a: Self::A, b: Self::B) -> Self
//@ ensures result.a() == a, result.b() == b,
    ;
}

/// Writes a kind of 2 parts.
pub(crate) fn write_parts2<K: Parts2>(kind: &K, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote
//@ ensures
//@     depth.left() > 0 && kind.a().is_value((depth.left() - 1) as nat) && kind.b().is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields2(kind.a(), kind.b()),
{
    let below = spent(depth.deeper())?;
    let (a, b) = kind.parts();
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields2(kind.a(), kind.b()));
    Ok(())
}

/// Reads a kind of 2 parts.
pub(crate) fn read_parts2<K: Parts2>(input: &[u8], at: usize, depth: DepthLeft) -> Reads<K>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.a().is_value((depth.left() - 1) as nat) && found.b().is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields2(found.a(), found.b()),
//@     forall|a: K::A, b: K::B| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields2(a, b))
//@         ==> (result matches Ok((found, next)) && found.a().same_as(&a) && found.b().same_as(&b)
//@             && next == at + fields2(a, b).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = K::A::decode(input, at, below.child())?;
    let (got_b, n2) = K::B::decode(input, n1, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@ }
    Ok((K::of(got_a, got_b), n2))
}

//@ /// 3 parts in a row.
//@ pub closed spec fn fields3<A: Canonical, B: Canonical, C: Canonical>(a: A, b: B, c: C) -> Seq<u8> { a.encoded() + b.encoded() + c.encoded() }

//@ pub proof fn lemma_fields3<A: Canonical, B: Canonical, C: Canonical>(a: A, b: B, c: C)
//@     ensures fields3(a, b, c) == a.encoded() + b.encoded() + c.encoded(),
//@ {
//@ }

/// Writes 3 parts in a row.
pub(crate) fn write3<A: Canonical, B: Canonical, C: Canonical>(
    a: &A,
    b: &B,
    c: &C,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields3(*a, *b, *c),
{
    let below = spent(depth.deeper())?;
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    c.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields3(*a, *b, *c));
    Ok(())
}

/// What reading 3 parts gives.
pub(crate) type Read3<A, B, C> = Result<((A, B, C), usize), InputError>;

/// Reads 3 parts in a row.
pub(crate) fn read3<A: Canonical, B: Canonical, C: Canonical>(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Read3<A, B, C>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.0.is_value((depth.left() - 1) as nat)
//@         && found.1.is_value((depth.left() - 1) as nat)
//@         && found.2.is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields3(found.0, found.1, found.2),
//@     forall|a: A, b: B, c: C| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields3(a, b, c))
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&a) && found.1.same_as(&b) && found.2.same_as(&c)
//@             && next == at + fields3(a, b, c).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = A::decode(input, at, below.child())?;
    let (got_b, n2) = B::decode(input, n1, below.child())?;
    let (got_c, n3) = C::decode(input, n2, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
    //@ }
    Ok(((got_a, got_b, got_c), n3))
}

/// A kind that is 3 parts in a row, whose writing and reading are said once for every such kind.
pub(crate) trait Parts3: Sized {
    type A: Canonical;
    type B: Canonical;
    type C: Canonical;
    //@ spec fn a(&self) -> Self::A;
    //@ spec fn b(&self) -> Self::B;
    //@ spec fn c(&self) -> Self::C;

    /// Its parts.
    fn parts(&self) -> (&Self::A, &Self::B, &Self::C)
//@ ensures *result.0 == self.a(), *result.1 == self.b(), *result.2 == self.c(),
    ;

    /// The kind these parts make.
    fn of(a: Self::A, b: Self::B, c: Self::C) -> Self
//@ ensures result.a() == a, result.b() == b, result.c() == c,
    ;
}

/// Writes a kind of 3 parts.
pub(crate) fn write_parts3<K: Parts3>(kind: &K, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote
//@ ensures
//@     depth.left() > 0 && kind.a().is_value((depth.left() - 1) as nat) && kind.b().is_value((depth.left() - 1) as nat) && kind.c().is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields3(kind.a(), kind.b(), kind.c()),
{
    let below = spent(depth.deeper())?;
    let (a, b, c) = kind.parts();
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    c.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields3(kind.a(), kind.b(), kind.c()));
    Ok(())
}

/// Reads a kind of 3 parts.
pub(crate) fn read_parts3<K: Parts3>(input: &[u8], at: usize, depth: DepthLeft) -> Reads<K>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.a().is_value((depth.left() - 1) as nat) && found.b().is_value((depth.left() - 1) as nat) && found.c().is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields3(found.a(), found.b(), found.c()),
//@     forall|a: K::A, b: K::B, c: K::C| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields3(a, b, c))
//@         ==> (result matches Ok((found, next)) && found.a().same_as(&a) && found.b().same_as(&b) && found.c().same_as(&c)
//@             && next == at + fields3(a, b, c).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = K::A::decode(input, at, below.child())?;
    let (got_b, n2) = K::B::decode(input, n1, below.child())?;
    let (got_c, n3) = K::C::decode(input, n2, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
    //@ }
    Ok((K::of(got_a, got_b, got_c), n3))
}

//@ /// 4 parts in a row.
//@ pub closed spec fn fields4<A: Canonical, B: Canonical, C: Canonical, D: Canonical>(a: A, b: B, c: C, d: D) -> Seq<u8> { a.encoded() + b.encoded() + c.encoded() + d.encoded() }

//@ pub proof fn lemma_fields4<A: Canonical, B: Canonical, C: Canonical, D: Canonical>(a: A, b: B, c: C, d: D)
//@     ensures fields4(a, b, c, d) == a.encoded() + b.encoded() + c.encoded() + d.encoded(),
//@ {
//@ }

/// Writes 4 parts in a row.
pub(crate) fn write4<A: Canonical, B: Canonical, C: Canonical, D: Canonical>(
    a: &A,
    b: &B,
    c: &C,
    d: &D,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat) && d.is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields4(*a, *b, *c, *d),
{
    let below = spent(depth.deeper())?;
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    c.encode(out, below.child())?;
    d.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields4(*a, *b, *c, *d));
    Ok(())
}

/// What reading 4 parts gives.
pub(crate) type Read4<A, B, C, D> = Result<((A, B, C, D), usize), InputError>;

/// Reads 4 parts in a row.
pub(crate) fn read4<A: Canonical, B: Canonical, C: Canonical, D: Canonical>(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Read4<A, B, C, D>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.0.is_value((depth.left() - 1) as nat)
//@         && found.1.is_value((depth.left() - 1) as nat)
//@         && found.2.is_value((depth.left() - 1) as nat)
//@         && found.3.is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields4(found.0, found.1, found.2, found.3),
//@     forall|a: A, b: B, c: C, d: D| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat) && d.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields4(a, b, c, d))
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&a) && found.1.same_as(&b) && found.2.same_as(&c) && found.3.same_as(&d)
//@             && next == at + fields4(a, b, c, d).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = A::decode(input, at, below.child())?;
    let (got_b, n2) = B::decode(input, n1, below.child())?;
    let (got_c, n3) = C::decode(input, n2, below.child())?;
    let (got_d, n4) = D::decode(input, n3, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
    //@     lemma_subrange_join(input@, at as int, n3 as int, n4 as int);
    //@ }
    Ok(((got_a, got_b, got_c, got_d), n4))
}

/// A kind that is 4 parts in a row, whose writing and reading are said once for every such kind.
pub(crate) trait Parts4: Sized {
    type A: Canonical;
    type B: Canonical;
    type C: Canonical;
    type D: Canonical;
    //@ spec fn a(&self) -> Self::A;
    //@ spec fn b(&self) -> Self::B;
    //@ spec fn c(&self) -> Self::C;
    //@ spec fn d(&self) -> Self::D;

    /// Its parts.
    fn parts(&self) -> (&Self::A, &Self::B, &Self::C, &Self::D)
//@ ensures *result.0 == self.a(), *result.1 == self.b(), *result.2 == self.c(), *result.3 == self.d(),
    ;

    /// The kind these parts make.
    fn of(a: Self::A, b: Self::B, c: Self::C, d: Self::D) -> Self
//@ ensures result.a() == a, result.b() == b, result.c() == c, result.d() == d,
    ;
}

/// Writes a kind of 4 parts.
pub(crate) fn write_parts4<K: Parts4>(kind: &K, out: &mut Vec<u8>, depth: DepthLeft) -> Wrote
//@ ensures
//@     depth.left() > 0 && kind.a().is_value((depth.left() - 1) as nat) && kind.b().is_value((depth.left() - 1) as nat) && kind.c().is_value((depth.left() - 1) as nat) && kind.d().is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields4(kind.a(), kind.b(), kind.c(), kind.d()),
{
    let below = spent(depth.deeper())?;
    let (a, b, c, d) = kind.parts();
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    c.encode(out, below.child())?;
    d.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields4(kind.a(), kind.b(), kind.c(), kind.d()));
    Ok(())
}

/// Reads a kind of 4 parts.
pub(crate) fn read_parts4<K: Parts4>(input: &[u8], at: usize, depth: DepthLeft) -> Reads<K>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.a().is_value((depth.left() - 1) as nat) && found.b().is_value((depth.left() - 1) as nat) && found.c().is_value((depth.left() - 1) as nat) && found.d().is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields4(found.a(), found.b(), found.c(), found.d()),
//@     forall|a: K::A, b: K::B, c: K::C, d: K::D| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat) && d.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields4(a, b, c, d))
//@         ==> (result matches Ok((found, next)) && found.a().same_as(&a) && found.b().same_as(&b) && found.c().same_as(&c) && found.d().same_as(&d)
//@             && next == at + fields4(a, b, c, d).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = K::A::decode(input, at, below.child())?;
    let (got_b, n2) = K::B::decode(input, n1, below.child())?;
    let (got_c, n3) = K::C::decode(input, n2, below.child())?;
    let (got_d, n4) = K::D::decode(input, n3, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
    //@     lemma_subrange_join(input@, at as int, n3 as int, n4 as int);
    //@ }
    Ok((K::of(got_a, got_b, got_c, got_d), n4))
}

//@ /// 5 parts in a row.
//@ pub closed spec fn fields5<A: Canonical, B: Canonical, C: Canonical, D: Canonical, E: Canonical>(a: A, b: B, c: C, d: D, e: E) -> Seq<u8> { a.encoded() + b.encoded() + c.encoded() + d.encoded() + e.encoded() }

//@ pub proof fn lemma_fields5<A: Canonical, B: Canonical, C: Canonical, D: Canonical, E: Canonical>(a: A, b: B, c: C, d: D, e: E)
//@     ensures fields5(a, b, c, d, e) == a.encoded() + b.encoded() + c.encoded() + d.encoded() + e.encoded(),
//@ {
//@ }

/// Writes 5 parts in a row.
pub(crate) fn write5<A: Canonical, B: Canonical, C: Canonical, D: Canonical, E: Canonical>(
    a: &A,
    b: &B,
    c: &C,
    d: &D,
    e: &E,
    out: &mut Vec<u8>,
    depth: DepthLeft,
) -> Result<(), InputError>
//@ ensures
//@     depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat) && d.is_value((depth.left() - 1) as nat) && e.is_value((depth.left() - 1) as nat) ==> result is Ok,
//@     result is Ok ==> final(out)@ == old(out)@ + fields5(*a, *b, *c, *d, *e),
{
    let below = spent(depth.deeper())?;
    a.encode(out, below.child())?;
    b.encode(out, below.child())?;
    c.encode(out, below.child())?;
    d.encode(out, below.child())?;
    e.encode(out, below.child())?;
    //@ assert(final(out)@ =~= old(out)@ + fields5(*a, *b, *c, *d, *e));
    Ok(())
}

/// What reading 5 parts gives.
pub(crate) type Read5<A, B, C, D, E> = Result<((A, B, C, D, E), usize), InputError>;

/// Reads 5 parts in a row.
pub(crate) fn read5<A: Canonical, B: Canonical, C: Canonical, D: Canonical, E: Canonical>(
    input: &[u8],
    at: usize,
    depth: DepthLeft,
) -> Read5<A, B, C, D, E>
//@ requires at <= input@.len() <= usize::MAX,
//@ ensures
//@     result matches Ok((found, next)) ==> at < next <= input@.len() && depth.left() > 0
//@         && found.0.is_value((depth.left() - 1) as nat)
//@         && found.1.is_value((depth.left() - 1) as nat)
//@         && found.2.is_value((depth.left() - 1) as nat)
//@         && found.3.is_value((depth.left() - 1) as nat)
//@         && found.4.is_value((depth.left() - 1) as nat)
//@         && input@.subrange(at as int, next as int) == fields5(found.0, found.1, found.2, found.3, found.4),
//@     forall|a: A, b: B, c: C, d: D, e: E| depth.left() > 0 && a.is_value((depth.left() - 1) as nat) && b.is_value((depth.left() - 1) as nat) && c.is_value((depth.left() - 1) as nat) && d.is_value((depth.left() - 1) as nat) && e.is_value((depth.left() - 1) as nat)
//@         && #[trigger] holds_at(input@, at as int, fields5(a, b, c, d, e))
//@         ==> (result matches Ok((found, next)) && found.0.same_as(&a) && found.1.same_as(&b) && found.2.same_as(&c) && found.3.same_as(&d) && found.4.same_as(&e)
//@             && next == at + fields5(a, b, c, d, e).len()),
{
    //@ broadcast use lemma_holds_at_both;
    let below = spent(depth.deeper())?;
    let (got_a, n1) = A::decode(input, at, below.child())?;
    let (got_b, n2) = B::decode(input, n1, below.child())?;
    let (got_c, n3) = C::decode(input, n2, below.child())?;
    let (got_d, n4) = D::decode(input, n3, below.child())?;
    let (got_e, n5) = E::decode(input, n4, below.child())?;
    //@ proof {
    //@     lemma_subrange_join(input@, at as int, n1 as int, n2 as int);
    //@     lemma_subrange_join(input@, at as int, n2 as int, n3 as int);
    //@     lemma_subrange_join(input@, at as int, n3 as int, n4 as int);
    //@     lemma_subrange_join(input@, at as int, n4 as int, n5 as int);
    //@ }
    Ok(((got_a, got_b, got_c, got_d, got_e), n5))
}

//@ } // verus!

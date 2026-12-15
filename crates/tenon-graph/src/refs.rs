//! Where the walk starts: the same commits as today's log (`log_tips` and `reflog_tips` in
//! `tenon-git/src/log.rs`), read faster.
//!
//! Peeling an annotated tag reads the tag object; the Linux kernel has about 900 of them
//! in a 6 GB pack, which took 35 ms with a warm disk cache and 700 ms with a cold one.
//! `packed-refs` stores every packed tag's peeled id (git writes it with
//! `fully-peeled`), so those are used when present; whether the peeled object is a commit
//! is then looked up in the [`Dag`] (or the object's header for one it does not know).

use std::collections::HashSet;

use gix::ObjectId;
use gix::commitgraph::Graph as CommitGraph;
use tenon_model::{Error, Result};

use crate::GraphQuery;
use crate::dag::{Dag, MISSING};
use crate::quick::Quick;

/// What is already known about the objects refs lead to.
#[derive(Clone, Copy)]
pub(crate) struct Known<'a> {
    pub(crate) dag: Option<&'a Dag>,
    pub(crate) graph: Option<&'a CommitGraph>,
    /// The last walk's starting points, sorted: commits.
    pub(crate) previous: &'a [ObjectId],
    pub(crate) non_commits: &'a HashSet<ObjectId>,
}

/// The commits `query` starts from, sorted by id, without duplicates: `HEAD` (unless
/// `only` is given), local and remote branches and tags (peeled to commits; refs to
/// other objects are left out), restricted to `only` and without `hidden`; with `reflog`,
/// also every commit the reflogs of `HEAD` and the local branches name. Also returns the
/// objects found not to be commits. Objects are read with `objects` where it can, which
/// spares setting up gix's object store; gix reads the rest.
pub(crate) fn tips(
    repo: &gix::Repository,
    known: Known<'_>,
    query: &GraphQuery,
    objects: Option<&Quick>,
) -> Result<(Vec<ObjectId>, Vec<ObjectId>)> {
    let mut found = Vec::new();
    let hash = repo.object_hash();
    let mut is_commit = |id: ObjectId| -> Result<Option<bool>> {
        if let Some(commit) = known_kind(known, &id) {
            return Ok(Some(commit));
        }
        let kind = match objects.and_then(|o| o.kind(&id)) {
            Some(kind) => Some(kind),
            None => repo
                .try_find_header(id)
                .map_err(Error::internal)?
                .map(|header| header.kind()),
        };
        let commit = kind == Some(gix::object::Kind::Commit);
        if !commit {
            found.push(id);
        }
        Ok(Some(commit))
    };
    let mut peel = |reference: &mut gix::Reference<'_>, direct: Option<ObjectId>| {
        objects
            .zip(direct)
            .and_then(|(objects, id)| quick_peel(objects, known, id, hash))
            .or_else(|| reference.peel_to_commit().ok().map(|commit| commit.id))
    };
    let tips = collect(repo, query, &mut is_commit, &mut peel)?
        .ok_or_else(|| Error::internal("the starting points could not be read"))?;
    Ok((tips, found))
}

/// The commit `id` leads to, following tags with `objects`; `None` if that takes gix.
fn quick_peel(
    objects: &Quick,
    known: Known<'_>,
    mut id: ObjectId,
    hash: gix::hash::Kind,
) -> Option<ObjectId> {
    for _ in 0..16 {
        if known_kind(known, &id) == Some(true) {
            return Some(id);
        }
        let (kind, data) = objects.read(&id)?;
        match kind {
            gix::object::Kind::Commit => return Some(id),
            gix::object::Kind::Tag => {
                id = gix::objs::TagRef::from_bytes(&data, hash).ok()?.target();
            }
            _ => return None,
        }
    }
    None
}

/// Whether `id` is a commit, if that is known without reading it.
pub(crate) fn known_kind(known: Known<'_>, id: &ObjectId) -> Option<bool> {
    if known.previous.binary_search(id).is_ok() {
        return Some(true);
    }
    if let Some(dag) = known.dag
        && let Some(node) = dag.lookup(id)
    {
        return Some(dag.flags[node as usize] & MISSING == 0);
    }
    if known.non_commits.contains(id) {
        return Some(false);
    }
    if known.graph.is_some_and(|g| g.lookup(id).is_some()) {
        return Some(true);
    }
    None
}

/// Whether `query` still starts from exactly `previous`, deciding without reading any
/// object when the refs did not move: every ref must lead to one of `previous` or to one
/// of `non_commits`. `false` as soon as one leads elsewhere.
pub(crate) fn unchanged(
    repo: &gix::Repository,
    query: &GraphQuery,
    previous: &[ObjectId],
    non_commits: &[ObjectId],
) -> Result<bool> {
    let mut is_commit = |id: ObjectId| -> Result<Option<bool>> {
        Ok(if previous.binary_search(&id).is_ok() {
            Some(true)
        } else if non_commits.binary_search(&id).is_ok() {
            Some(false)
        } else {
            None
        })
    };
    let mut peel = |reference: &mut gix::Reference<'_>, _: Option<ObjectId>| {
        reference.peel_to_commit().ok().map(|commit| commit.id)
    };
    Ok(collect(repo, query, &mut is_commit, &mut peel)?.is_some_and(|tips| tips == previous))
}

/// Peels a ref (whose direct target, when known, is given) to a commit.
pub(crate) type Peel<'a> =
    dyn FnMut(&mut gix::Reference<'_>, Option<ObjectId>) -> Option<ObjectId> + 'a;

/// The starting points, with `is_commit` deciding which objects are commits (`None`:
/// undecided, which ends the collection with `None`) and `peel` peeling tags.
pub(crate) fn collect(
    repo: &gix::Repository,
    query: &GraphQuery,
    is_commit: &mut dyn FnMut(ObjectId) -> Result<Option<bool>>,
    peel: &mut Peel<'_>,
) -> Result<Option<Vec<ObjectId>>> {
    let mut tips = Vec::new();
    if query.only.is_empty()
        && let Some(id) = repo.head().map_err(Error::internal)?.id()
    {
        tips.push(id.detach());
    }
    let platform = repo.references().map_err(Error::internal)?;
    let groups = [
        platform.local_branches().map_err(Error::internal)?,
        platform.remote_branches().map_err(Error::internal)?,
        platform.tags().map_err(Error::internal)?,
    ];
    for group in groups {
        for reference in group {
            let mut reference = reference.map_err(Error::internal)?;
            let name = reference.name().as_bstr().to_string();
            if (!query.only.is_empty() && !query.only.contains(&name))
                || query.hidden.contains(&name)
            {
                continue;
            }
            let direct = direct_target(repo, &reference);
            let decided = match direct {
                Some((id, _)) => is_commit(id)?,
                None => Some(false),
            };
            match (direct, decided) {
                (_, None) => return Ok(None),
                (Some((id, _)), Some(true)) => tips.push(id),
                // A fully peeled tag that leads to a tree or a blob.
                (Some((_, true)), Some(false)) => {}
                // A tag object (or something else) to peel, or a symbolic ref.
                _ => {
                    if let Some(commit) = peel(&mut reference, direct.map(|d| d.0)) {
                        tips.push(commit);
                    }
                }
            }
        }
    }
    if query.reflog {
        let Some(more) = reflog_tips(repo, is_commit)? else {
            return Ok(None);
        };
        tips.extend(more);
    }
    tips.sort();
    tips.dedup();
    Ok(Some(tips))
}

/// The object `reference` leads to without reading objects: following symbolic refs, and
/// with whether it is fully peeled (from `packed-refs`). `None` if that takes reading.
fn direct_target(
    repo: &gix::Repository,
    reference: &gix::Reference<'_>,
) -> Option<(ObjectId, bool)> {
    let mut inner = reference.inner().clone();
    for _ in 0..5 {
        match (&inner.peeled, &inner.target) {
            (Some(peeled), _) => return Some((*peeled, true)),
            (None, gix::refs::Target::Object(id)) => return Some((*id, false)),
            (None, gix::refs::Target::Symbolic(name)) => {
                inner = repo.find_reference(name.as_ref()).ok()?.inner().clone();
            }
        }
    }
    None
}

/// Every commit the reflogs of `HEAD` and the local branches name, old and new sides.
fn reflog_tips(
    repo: &gix::Repository,
    is_commit: &mut dyn FnMut(ObjectId) -> Result<Option<bool>>,
) -> Result<Option<Vec<ObjectId>>> {
    let mut names = vec!["HEAD".to_owned()];
    let platform = repo.references().map_err(Error::internal)?;
    for reference in platform.local_branches().map_err(Error::internal)? {
        names.push(
            reference
                .map_err(Error::internal)?
                .name()
                .as_bstr()
                .to_string(),
        );
    }
    let mut tips = Vec::new();
    for name in names {
        let Ok(reference) = repo.find_reference(name.as_str()) else {
            continue;
        };
        let mut log = reference.log_iter();
        let Ok(Some(lines)) = log.all() else {
            continue;
        };
        for line in lines.flatten() {
            for id in [line.previous_oid(), line.new_oid()] {
                if id.is_null() {
                    continue;
                }
                match is_commit(id)? {
                    Some(true) => tips.push(id),
                    Some(false) => {}
                    None => return Ok(None),
                }
            }
        }
    }
    Ok(Some(tips))
}

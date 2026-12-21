"""Spaces: small web apps agents build for people, kept beside their sessions.

* :mod:`~pantheon.spaces.service` — one viewer's operations, used by the
  ``/v1/spaces`` routes (:mod:`pantheon.server.spaces`).
* :mod:`~pantheon.spaces.access` — :class:`SpaceAccess`, who may do what.
* :mod:`~pantheon.spaces.documents` — revisioned records on create-only files.
* :mod:`~pantheon.spaces.constraints` — guides and cross-record rules.
* :mod:`~pantheon.spaces.actions` — declared actions and the action ledger.
* :mod:`~pantheon.spaces.progress` — action progress from session state.

Storage is a :class:`~pantheon.stores.space_store.SpaceStore`. See
``designs/SPACES.md``.
"""

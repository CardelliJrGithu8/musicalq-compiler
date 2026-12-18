"""Filesystem-only admission for cooperative, single-publication recorders."""
from hashlib import sha256
import json
import os
from pathlib import Path
import uuid


class Refused(RuntimeError):
    pass


def exists(path):
    return os.path.lexists(path)


def encoded(value):
    return (json.dumps(value, sort_keys=True, indent=2)+'\n').encode('utf-8')


def metadata(path):
    try:
        data = path.read_bytes()
        value = json.loads(data)
    except (OSError, ValueError) as error:
        raise Refused('missing or malformed entry metadata') from error
    if not isinstance(value,dict) or type(value.get('schema')) is not int or value['schema'] != 1:
        raise Refused('entry metadata schema differs')
    return data, value


def write_new(path, data):
    with Path(path).open('xb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


class Entry:
    def __init__(self, root, home):
        self.root = Path(root).resolve()
        self.home = Path(home).absolute()
        # Reject namespace aliases before creating directories or reading markers.
        if self.home.resolve() != self.home or not self.home.is_relative_to(self.root):
            raise Refused('output must be a canonical location inside the declared workspace')
        self.receipt = self.home/'validation.json'
        self.reservation = self.home/'.campaign-entry.json'
        self.outcome = self.home/'.campaign-outcome.json'

    @classmethod
    def claim(cls, root, home):
        entry = cls(root, home)
        # Do not parse an existing receipt: any directory entry closes admission.
        if exists(entry.receipt):
            raise Refused('existing final receipt; no recording work is admitted')
        if exists(entry.reservation) or exists(entry.outcome):
            raise Refused('reserved or closed entry; preserve history and use explicit fresh recovery')
        entry.home.mkdir(parents=True, exist_ok=True)
        entry.marker = encoded({'schema':1, 'token':uuid.uuid4().hex, 'home':str(entry.home)})
        try:
            write_new(entry.reservation, entry.marker)
        except FileExistsError as error:
            raise Refused('another entrant owns this reservation') from error
        # A partial reservation on any other failure is intentionally left closed.
        entry.check()
        return entry

    def check(self):
        if self.reservation.read_bytes() != self.marker:
            raise Refused('reservation ownership changed')
        if exists(self.receipt) or exists(self.outcome):
            raise Refused('receipt or terminal outcome appeared before recording')

    def run(self, body):
        """Invoke body only after admission; publish exclusively and never unlock."""
        try:
            self.check()
            result = body(self)
            data = encoded(result)
            self.check()
            write_new(self.receipt, data)
        except BaseException as error:
            # Terminal evidence is exclusive too; a damaged outcome stays closed.
            if not exists(self.outcome):
                write_new(self.outcome, encoded({'schema':1, 'status':'FAILED',
                          'reservation_sha256':sha256(self.marker).hexdigest(),
                          'receipt_present':exists(self.receipt),
                          'error_type':type(error).__name__, 'error':str(error)}))
            raise
        write_new(self.outcome, encoded({'schema':1, 'status':'PUBLISHED',
                  'reservation_sha256':sha256(self.marker).hexdigest(),
                  'receipt_sha256':sha256(data).hexdigest()}))
        return result


def recover_into(root, previous, destination, expected_reservation_sha256):
    """Explicitly link a terminal failure to a fresh home; never unlock previous."""
    old = Entry(root, previous)
    fresh = Entry(root, destination)
    if fresh.home.is_relative_to(old.home) or old.home.is_relative_to(fresh.home):
        raise Refused('recovery homes must be separate')
    if exists(fresh.home) or exists(old.receipt):
        raise Refused('fresh destination required and previous receipt must be absent')
    marker, identity = metadata(old.reservation)
    digest = sha256(marker).hexdigest()
    if digest != expected_reservation_sha256:
        raise Refused('previous reservation identity differs')
    if (identity.get('home') != str(old.home)
        or not isinstance(identity.get('token'),str) or len(identity['token']) != 32
        or any(c not in '0123456789abcdef' for c in identity['token'])):
        raise Refused('malformed previous reservation cannot recover')
    status_bytes, status = metadata(old.outcome)
    if ((status.get('status'), status.get('reservation_sha256')) != ('FAILED', digest)
        or status.get('receipt_present') is not False):
        raise Refused('only a retained terminal failure without a receipt can recover')
    entry = Entry.claim(root, fresh.home)
    if exists(old.receipt) or old.reservation.read_bytes() != marker or old.outcome.read_bytes() != status_bytes:
        raise Refused('previous failure changed during recovery; new reservation stays closed')
    write_new(entry.home/'recovery.json', encoded({'schema':1, 'previous':str(old.home),
              'reservation_sha256':digest, 'outcome_sha256':sha256(status_bytes).hexdigest(),
              'previous_entry_preserved':True}))
    return entry

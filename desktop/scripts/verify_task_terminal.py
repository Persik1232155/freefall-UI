"""Test-only observer of Freefall's actual rendered inactive transcript."""
TERMINAL_LABELS=('Ended','Error','Session finished.','Stopped.')
BUTTONS={'push button','button'}
def classify_terminal(query,owned_webkit=False):
    def exact(label,roles=None):
        hits=[h for h in query(label) if h.get('name_exact') and (roles is None or h.get('role') in roles or (owned_webkit and h.get('role')=='' and h.get('owned_exact') is True and 'Action' in h.get('interfaces',[])))]
        return len(hits)==1
    # Export exists only in an inactive transcript (app.js renderTask).
    # In contrast to OCR or a missing Stop button, it is positive evidence.
    if not exact('Export',BUTTONS) or not exact('Task output'):
        return None
    if exact('Error'):return 'error'
    if exact('Ended'):
        if exact('Stopped.'):return 'stopped'
        if exact('Session finished.'):return 'finished'
        return 'ended_unknown'
    return None

def is_success(status):
    return status=='finished'

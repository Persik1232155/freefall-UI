"""Test-only observer of Freefall's actual rendered inactive transcript."""
TERMINAL_LABELS=('Ended','Error','Session finished.','Stopped.')
BUTTONS={'push button','button'}
def classify_terminal(query):
    def exact(label,roles=None):
        return any(h.get('name_exact') and (roles is None or h.get('role') in roles) for h in query(label))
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

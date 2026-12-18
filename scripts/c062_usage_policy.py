"""Current owner-directed usage policy; pure validation, no execution authority.

Owner, 2026-10-19: "Remove any 60% threshold and just get the work done that
needs to get done." Percentages are validated as metadata, with no minimum.
The caller supplies a current actual clock and an actual account observation.
"""
POLICY_ID = 'explicituser20261019no_percent_floor'
EXPECTED_RESET = 1792907925


def assess(context, *, now, expected_reset=EXPECTED_RESET):
    """Return a serializable assessment without I/O, clocks or service calls."""
    reasons = []
    valid_clock = type(now) is int and now >= 0
    valid_reset = type(expected_reset) is int and expected_reset > 0
    if not valid_clock:
        reasons.append('current time must be an exact nonnegative integer')
    if not valid_reset:
        reasons.append('expected reset must be an exact positive integer')
    mapping = context if type(context) is dict else {}
    if type(context) is not dict:
        reasons.append('context must be a dictionary')
    allowed = mapping.get('ordinary_usage_allowed') is True
    if not allowed:
        reasons.append('ordinary account usage is not allowed')
    observed = mapping.get('usage')
    integers = type(observed) is dict and all(type(observed.get(name)) is int
        for name in ('remaining_percent','observed_at','reset'))
    usage,age = None,None
    if not integers:
        reasons.append('usage fields must be exact integers; booleans are invalid')
    else:
        usage = {name:observed[name] for name in ('remaining_percent','observed_at','reset')}
        if not 0 <= usage['remaining_percent'] <= 100:
            reasons.append('remaining percentage is outside 0..100')
        if valid_clock:
            age = now-usage['observed_at']
            if not 0 <= age <= 300:
                reasons.append('usage observation is stale or in the future')
            if now >= usage['reset']:
                reasons.append('usage window has expired')
        if valid_reset and usage['reset'] != expected_reset:
            reasons.append('usage window does not match the expected reset')
    return {'policy_id':POLICY_ID,'eligible':not reasons,'reasons':reasons,
            'ordinary_usage_allowed':allowed,'checked_at':now if valid_clock else None,
            'expected_reset':expected_reset if valid_reset else None,'age_seconds':age,'usage':usage,
            'remaining_percentage_minimum':None,'grants_execution_authority':False}


def require(context, *, now, expected_reset=EXPECTED_RESET):
    """Return the same assessment or refuse; never grant process authority."""
    result = assess(context,now=now,expected_reset=expected_reset)
    if not result['eligible']:
        raise ValueError(POLICY_ID+': '+'; '.join(result['reasons']))
    return result

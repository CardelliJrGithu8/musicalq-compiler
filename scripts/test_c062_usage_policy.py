"""Focused modeled policy boundaries; no tools, account access or processes."""
import copy
import unittest
import c062_usage_policy as policy

NOW = policy.EXPECTED_RESET-1000


class UsagePolicyTests(unittest.TestCase):
    def context(self, remaining=44, age=0):
        return {'ordinary_usage_allowed':True,'usage':{'remaining_percent':remaining,
                'observed_at':NOW-age,'reset':policy.EXPECTED_RESET}}

    def test_no_percentage_floor_and_inclusive_age_boundaries(self):
        for percentage in (0,44,59,60,100):
            for age in (0,300):
                with self.subTest(percentage=percentage,age=age):
                    result = policy.require(self.context(percentage,age),now=NOW)
                    self.assertTrue(result['eligible'])
                    self.assertEqual(result['policy_id'],'explicituser20261019no_percent_floor')
                    self.assertEqual(result['age_seconds'],age)
                    self.assertIsNone(result['remaining_percentage_minimum'])
                    self.assertFalse(result['grants_execution_authority'])

    def test_percentage_validity_is_separate_from_a_floor(self):
        for invalid in (-1,101,True,False,44.0,'44',None):
            with self.subTest(invalid=invalid):
                context = self.context()
                context['usage']['remaining_percent'] = invalid
                self.assertFalse(policy.assess(context,now=NOW)['eligible'])
                with self.assertRaises(ValueError):
                    policy.require(context,now=NOW)

    def test_ordinary_account_permission_is_still_required(self):
        for permission in (False,1,'true',None):
            with self.subTest(permission=permission):
                context = self.context(0)
                context['ordinary_usage_allowed'] = permission
                self.assertFalse(policy.assess(context,now=NOW)['eligible'])

    def test_stale_future_wrong_and_expired_windows_are_refused(self):
        for age in (-1,301):
            self.assertFalse(policy.assess(self.context(age=age),now=NOW)['eligible'])
        context = self.context()
        context['usage']['reset'] += 1
        self.assertFalse(policy.assess(context,now=NOW)['eligible'])
        for now in (policy.EXPECTED_RESET,policy.EXPECTED_RESET+1):
            context = self.context()
            context['usage']['observed_at'] = now
            self.assertFalse(policy.assess(context,now=now)['eligible'])

    def test_all_observation_and_clock_fields_reject_boolean_or_inexact_types(self):
        for field in ('observed_at','reset'):
            for invalid in (True,False,1.0,'1',None):
                context = self.context()
                context['usage'][field] = invalid
                self.assertFalse(policy.assess(context,now=NOW)['eligible'])
        for now in (True,False,float(NOW),str(NOW),None,-1):
            self.assertFalse(policy.assess(self.context(),now=now)['eligible'])
        for reset in (True,False,float(policy.EXPECTED_RESET),str(policy.EXPECTED_RESET),None,0):
            self.assertFalse(policy.assess(self.context(),now=NOW,expected_reset=reset)['eligible'])

    def test_missing_malformed_contexts_refuse_without_mutating_input(self):
        for context in (None,[],{}, {'ordinary_usage_allowed':True},
                        {'ordinary_usage_allowed':True,'usage':None}):
            self.assertFalse(policy.assess(context,now=NOW)['eligible'])
        for field in ('remaining_percent','observed_at','reset'):
            context = self.context()
            del context['usage'][field]
            self.assertFalse(policy.assess(context,now=NOW)['eligible'])
        context = self.context(0,300)
        before = copy.deepcopy(context)
        policy.require(context,now=NOW)
        self.assertEqual(context,before)


if __name__ == '__main__':
    unittest.main()

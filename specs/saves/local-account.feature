# Status: DRAFT (not approved)

Feature: Keep each local driver's identity and saved progress

  # Evidence [OBSERVED]: v0.5.0 Local Launcher guide, existing accounts and starting
  # resources. The release-era tester preset applied once to a new account.
  @SAV-ACC-001
  Scenario: Preparing an existing account again keeps its current balance
    Given a local driver has spent some of the cash the account started with
    When that same data folder is prepared again
    Then the original driver keeps the saved balance without a top-up

  # Evidence [OBSERVED]: v0.5.0 Garage Upgrades guide, independent account purchase
  # and restart check. The other driver's save in that directory was compared before and after.
  @SAV-ACC-002
  Scenario: Buying an upgrade changes only the buyer's save
    Given two local drivers have separate saves in one state directory
    When the first driver buys and equips an upgrade
    Then the second driver's saved account is unchanged

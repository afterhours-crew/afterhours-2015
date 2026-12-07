# Status: APPROVED 2026-12-07 e269b601608a00a0

Feature: Read and save local driver settings

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 9/10 and 9/11 returned the saved key for its owner and the record-not-found error for the other account.
  @MNU-SET-001
  Scenario: Saving a setting changes only that driver’s stored preferences
    Given two local drivers have independent settings stores
    When the first driver saves a setting and both drivers open fresh sessions
    Then reading the key returns the saved value to the first driver
    And the other driver receives the record-not-found error for the same key

  # Evidence [OBSERVED]: Nov 2 inventory at dd364dc and the Dec 7 portable replay with constructed inputs. 2050/72–73 retained the untouched floating-point preference; 9/12 still returned the unrelated string key.
  @MNU-SET-002
  Scenario: Autolog preference edits preserve unrelated settings and can be read back by their owner
    Given the signed-in driver has existing numeric and floating-point preferences
    When the driver updates one numeric preference, commits it and requests their settings
    Then the response identifies the driver and returns the new preference with the unchanged floating-point setting
    And loading all string settings still returns the unrelated saved key

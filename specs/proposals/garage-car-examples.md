# Use the playtest cars as examples of garage ownership rules

For owner review. The approved files keep their existing text and fingerprints. The tagged car-ownership guide and release regressions use a customized MX-5 and a Volvo to distinguish two vehicles. The proposed rules identify cars by ownership and slot. The same two vehicles can continue to serve as test inputs.

## GAR-OWN-002

    Given the garage has restarted with one car active and a customized car in a secondary slot
    When the player selects the secondary car
    Then that car becomes active with its own appearance, installed parts and tuning
    And the previously active car takes the vacated slot with its own equipment

## GAR-WHS-001

    Given a customized car occupies a secondary garage slot
    When the player moves it to the warehouse
    Then that slot becomes available for another car
    And the stored car remains owned with the same parts, appearance and tuning
    And the balance stays the same

## GAR-WHS-002

    Given the warehouse holds a customized car and a secondary garage slot is free
    When the player retrieves the stored car into that slot
    Then the same customized car occupies the selected slot
    And it leaves the warehouse without a charge

## GAR-WHS-003

    Given all five garage slots are filled and the player also owns a car in the warehouse
    When the player swaps the stored car for a car in a secondary slot
    Then the stored car takes the selected slot and the displaced car moves into the warehouse
    And each car keeps its inventory and the balance stays the same

## GAR-WHS-004

    Given the player stored two cars including a customized car before closing the game and server
    When the player reopens the warehouse after restart
    Then both stored cars appear in the list
    When the player retrieves the customized car and makes it active
    Then its finish, installed parts and tuning are retained while the other car stays stored

The original examples and their release evidence are in [garage ownership](../garage/buying-selecting-selling-cars.feature) and [the warehouse](../garage/warehouse.feature).

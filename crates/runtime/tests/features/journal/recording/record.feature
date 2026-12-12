@record
Feature: Driver records

  Rule: Each append keeps the previous entries in order

    Scenario: An empty event after different record kinds
      When I open the journal
      Then the journal tail has 0 records
      When the driver records an envelope
      And the driver records a fork
      And the driver records a renewal
      And the driver records nothing
      And I open the journal
      Then the journal tail has 3 records
      And the journal tail matches the driver records in order

    Scenario: A mixed batch is one driver event
      When I open the journal
      And the driver records all three kinds together
      And the driver records nothing
      And I open the journal
      Then the journal tail has 3 records
      And the journal tail matches the driver records in order

  Rule: Retention changes checkpoint the replica immediately

    Scenario: Change retention before the periodic checkpoint
      Given a driver recording a new group
      When the driver sets the retention cutoff to 42
      And I open the journal
      Then the journal holds a current checkpoint
      And the journal tail has 0 records
      And the restored retention cutoff is 42

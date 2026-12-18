module PoolsLaunchTest exposing (suite)

import Expect
import Helpers exposing (canRedoPools, stepAfterPhaseChange)
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (MatchV, Step(..))
import View.Pools exposing (courtsSection, distributionSection)


poolMatch : String -> MatchV
poolMatch status =
    { id = "m1"
    , teamA = "a"
    , teamB = "b"
    , status = status
    , court = Nothing
    , doneOrder = Nothing
    , pointsA = 0
    , pointsB = 0
    , pool = Just "p1"
    , sets = []
    , conceded = False
    , irregular = False
    , startedAt = Nothing
    }


suite : Test
suite =
    describe "launching the pools"
        [ test "launching the pools moves the organiser to the courts" <|
            \_ ->
                stepAfterPhaseChange "Draft" "PoolPhase" StepPools
                    |> Expect.equal StepBoard
        , test "a refresh without phase change keeps the current tab" <|
            \_ ->
                stepAfterPhaseChange "PoolPhase" "PoolPhase" StepPools
                    |> Expect.equal StepPools
        , test "the distribution buttons are offered while preparing" <|
            \_ ->
                distributionSection "Draft" 10 "2"
                    |> Query.fromHtml
                    |> Query.has [ Selector.containing [ Selector.text "Répartir" ] ]
        , test "the distribution buttons disappear once the pools are launched" <|
            \_ ->
                distributionSection "PoolPhase" 10 "2"
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.containing [ Selector.text "Répartir" ] ]
        , test "the number of courts is set while preparing" <|
            \_ ->
                courtsSection "Draft" "3"
                    |> Query.fromHtml
                    |> Query.has [ Selector.containing [ Selector.text "Définir" ] ]
        , test "the number of courts is no longer offered once launched" <|
            \_ ->
                courtsSection "PoolPhase" "3"
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.containing [ Selector.text "Définir" ] ]
        , test "redoing the pools is not offered before the courts are loaded" <|
            \_ ->
                canRedoPools "PoolPhase" []
                    |> Expect.equal False
        , test "redoing the pools is offered while no pool match is done" <|
            \_ ->
                canRedoPools "PoolPhase" [ poolMatch "Pending" ]
                    |> Expect.equal True
        , test "redoing the pools is withdrawn after the first score" <|
            \_ ->
                canRedoPools "PoolPhase" [ poolMatch "Done", poolMatch "Pending" ]
                    |> Expect.equal False
        ]

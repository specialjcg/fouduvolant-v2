module OpeningStepTest exposing (suite)

import Expect
import Helpers exposing (openingStep)
import Test exposing (Test, describe, test)
import Types exposing (Step(..))


suite : Test
suite =
    describe "tab shown when a tournament opens"
        [ test "a tournament being prepared opens on its teams" <|
            \_ -> openingStep Nothing "Draft" |> Expect.equal StepTeams
        , test "a tournament in its pools opens on the courts" <|
            \_ -> openingStep Nothing "PoolPhase" |> Expect.equal StepBoard
        , test "a tournament in its bracket opens on the courts" <|
            \_ -> openingStep Nothing "BracketPhase" |> Expect.equal StepBoard
        , test "a finished tournament opens on its ranking" <|
            \_ -> openingStep Nothing "Finished" |> Expect.equal StepRanking
        , test "a tab named in the link wins" <|
            \_ -> openingStep (Just StepSchedule) "PoolPhase" |> Expect.equal StepSchedule
        ]

module WideLayoutTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Types exposing (Step(..))
import View exposing (mainWidthClass)


suite : Test
suite =
    describe "steps that need the whole screen width"
        [ test "the courts use the whole width" <|
            \_ ->
                mainWidthClass (Just StepBoard) |> Expect.equal "wide"
        , test "the forecast uses the whole width" <|
            \_ ->
                mainWidthClass (Just StepSchedule) |> Expect.equal "wide"
        , test "the bracket uses the whole width" <|
            \_ ->
                mainWidthClass (Just StepFinals) |> Expect.equal "wide"
        , test "team entry keeps a readable column" <|
            \_ ->
                mainWidthClass (Just StepTeams) |> Expect.equal ""
        , test "the tournament list keeps a readable column" <|
            \_ ->
                mainWidthClass Nothing |> Expect.equal ""
        ]

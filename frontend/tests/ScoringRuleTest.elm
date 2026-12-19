module ScoringRuleTest exposing (suite)

import Decoders exposing (scoringRuleDec)
import Expect
import Json.Decode as D
import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..), ScoringRule(..))
import View.Board exposing (bwfWarning)
import View.ScoringRule exposing (scoringRuleToggle)


irregularMatch =
    { id = "m1"
    , teamA = "a"
    , teamB = "b"
    , status = "Done"
    , court = Nothing
    , doneOrder = Nothing
    , pointsA = 0
    , pointsB = 9
    , pool = Nothing
    , sets = [ ( 0, 9 ) ]
    , conceded = False
    , irregular = True
    , startedAt = Nothing
    }


suite : Test
suite =
    describe "scoring rule"
        [ test "switching free scoring on from BWF" <|
            \_ ->
                scoringRuleToggle Bwf
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "input" ]
                    |> Event.simulate (Event.check True)
                    |> Event.expect (SetScoringRule Free)
        , test "switching free scoring off goes back to BWF" <|
            \_ ->
                scoringRuleToggle Free
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "input" ]
                    |> Event.simulate (Event.check False)
                    |> Event.expect (SetScoringRule Bwf)
        , test "an out-of-rules score is flagged under BWF rules" <|
            \_ ->
                bwfWarning Bwf irregularMatch
                    |> Query.fromHtml
                    |> Query.has [ Selector.text "Score hors BWF" ]
        , test "an out-of-rules score is not flagged under free scoring" <|
            \_ ->
                bwfWarning Free irregularMatch
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.text "Score hors BWF" ]
        , test "decodes free scoring" <|
            \_ ->
                D.decodeString scoringRuleDec "\"Free\""
                    |> Expect.equal (Ok Free)
        , test "anything else scores by BWF rules" <|
            \_ ->
                D.decodeString scoringRuleDec "\"Bwf\""
                    |> Expect.equal (Ok Bwf)
        ]

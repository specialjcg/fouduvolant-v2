module ScoreFormTest exposing (suite)

import Expect
import Html.Attributes exposing (attribute)
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..))
import View.ScoreForm exposing (scoreForm)


liveScore : Query.Single Msg
liveScore =
    scoreForm { matchId = "m-1", scores = ( "", "" ), submit = SubmitScore "m-1", cancel = Nothing, layout = "row" }
        |> Query.fromHtml


suite : Test
suite =
    describe "score form"
        [ test "OK is the main action, not a secondary button" <|
            \_ ->
                liveScore
                    |> Query.find [ Selector.tag "button", Selector.containing [ Selector.text "OK" ] ]
                    |> Query.hasNot [ Selector.class "secondary" ]
        , test "score fields open the numeric keypad without spinner arrows" <|
            \_ ->
                liveScore
                    |> Query.findAll [ Selector.tag "input", Selector.attribute (attribute "inputmode" "numeric") ]
                    |> Query.count (Expect.equal 2)
        ]

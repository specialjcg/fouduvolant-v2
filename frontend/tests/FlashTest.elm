module FlashTest exposing (suite)

import Expect
import Html.Attributes exposing (attribute)
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (ScoreAction(..))
import Test.Html.Event as Event
import Types exposing (Msg(..))
import View.Flash exposing (errorBanner, flashView, scoreSavedText)


suite : Test
suite =
    describe "feedback after an action"
        [ test "a live set says which score was saved" <|
            \_ ->
                scoreSavedText { action = LiveScore, matchId = "m-1", a = 21, b = 15 }
                    |> Expect.equal "Set 21 – 15 enregistré"
        , test "a correction says it corrected the score" <|
            \_ ->
                scoreSavedText { action = ScoreCorrection, matchId = "m-1", a = 19, b = 21 }
                    |> Expect.equal "Score corrigé : 19 – 21"
        , test "the message is announced to screen readers" <|
            \_ ->
                flashView (Just { id = 1, text = "Set 21 – 15 enregistré" })
                    |> Query.fromHtml
                    |> Query.has [ Selector.attribute (attribute "role" "status"), Selector.text "Set 21 – 15 enregistré" ]
        , test "nothing is shown without a message" <|
            \_ ->
                flashView Nothing
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.attribute (attribute "role" "status") ]
        , test "an error stays on screen as an alert, whatever the scroll" <|
            \_ ->
                errorBanner (Just "Score refusé")
                    |> Query.fromHtml
                    |> Query.has [ Selector.attribute (attribute "role" "alert"), Selector.class "error-banner", Selector.text "Score refusé" ]
        , test "the error can be dismissed" <|
            \_ ->
                errorBanner (Just "Score refusé")
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button" ]
                    |> Event.simulate Event.click
                    |> Event.expect DismissError
        , test "no banner without an error" <|
            \_ ->
                errorBanner Nothing
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.attribute (attribute "role" "alert") ]
        ]

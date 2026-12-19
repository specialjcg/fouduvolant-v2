module CloseAfterMatchTest exposing (suite)

import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..))
import View.Board exposing (closeAfterMatchButton, closingNotice)


suite : Test
suite =
    describe "closing a court after its match"
        [ test "is offered on a court playing a match while another court stays open" <|
            \_ ->
                closeAfterMatchButton { phase = "PoolPhase", openCourts = 2, playing = True } "c2"
                    |> Query.fromHtml
                    |> Event.simulate Event.click
                    |> Event.expect (CloseCourtAfterMatch "c2")
        , test "is not offered on a free court" <|
            \_ ->
                closeAfterMatchButton { phase = "PoolPhase", openCourts = 2, playing = False } "c2"
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "is not offered on the last open court" <|
            \_ ->
                closeAfterMatchButton { phase = "BracketPhase", openCourts = 1, playing = True } "c1"
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "is not offered once the tournament is over" <|
            \_ ->
                closeAfterMatchButton { phase = "Finished", openCourts = 3, playing = True } "c1"
                    |> Query.fromHtml
                    |> Query.hasNot [ Selector.tag "button" ]
        , test "a closing court says it closes after its match" <|
            \_ ->
                closingNotice "c2"
                    |> Query.fromHtml
                    |> Query.has [ Selector.text "Ferme après ce match" ]
        , test "a closing court can be kept" <|
            \_ ->
                closingNotice "c2"
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button" ]
                    |> Event.simulate Event.click
                    |> Event.expect (KeepCourt "c2")
        ]
